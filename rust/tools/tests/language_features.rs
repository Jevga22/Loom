#![forbid(unsafe_code)]

mod language;

use loom_compiler::{
    CompileError, ModuleSource, NodeKind, Record, Value,
    Value::{Bool, Double, Int, Null},
    libraries::Libraries,
};
use loom_runtime::{
    model::Trust,
    session::{Event, Session},
};
use loom_tools::{json, runner::values::with_inputs};

fn value(json: &str) -> Value {
    json::parse(json).unwrap()
}

fn build(source: &str, modules: &[(&str, &str)]) -> Result<Vec<u8>, CompileError> {
    let resolve = |path: &str, _: Option<&str>| {
        let (_, text) = modules.iter().find(|(name, _)| *name == path).expect(path);
        Ok(ModuleSource {
            id: path.into(),
            text: (*text).into(),
        })
    };
    let doc = language::compile(
        source,
        loom_compiler::Trust::App,
        &Libraries::standard(),
        if modules.is_empty() {
            None
        } else {
            Some(&resolve)
        },
    )?;
    Ok(doc.encoded().unwrap())
}

fn error(source: &str) -> CompileError {
    build(source, &[]).unwrap_err()
}

struct Page<'a>(Session<'a>);

impl<'a> Page<'a> {
    fn open(bytes: &'a [u8]) -> Self {
        Self(Session::open_restricted(bytes, Trust::Untrusted, &[], &[]).unwrap())
    }
    fn root_text(&self) -> String {
        language::text(&self.0, 0)
    }

    fn texts(&self) -> Vec<String> {
        self.0
            .instances()
            .iter()
            .enumerate()
            .filter(|(_, instance)| instance.kind == NodeKind::Text as u8)
            .map(|(index, _)| language::text(&self.0, index))
            .collect()
    }

    fn get(&self, name: &str) -> Value {
        language::state(&self.0, name)
    }

    fn set(&mut self, name: &str, v: Value) {
        let slot = language::slot(&self.0, name);
        with_inputs(&[&v], |args| {
            self.0.step(&[Event::Set(slot, args[0])]).unwrap();
            Ok(())
        })
        .unwrap();
    }
    fn handle(&mut self, name: &str, args: &[Value]) {
        assert!(self.0.has_handler(name), "{name}");
        with_inputs(&args.iter().collect::<Vec<_>>(), |args| {
            self.0.step(&[Event::Handler(name, args)]).unwrap();
            Ok(())
        })
        .unwrap();
    }
}

fn texts(source: &str) -> Vec<String> {
    Page::open(&build(source, &[]).unwrap()).texts()
}

fn example(name: &str) -> &'static str {
    include_str!("fixtures/language_features.txt")
        .split("@@ ")
        .filter_map(|part| part.split_once('\n'))
        .find(|(title, _)| title.trim_end() == name)
        .expect(name)
        .1
        .trim_end()
}

#[test]
fn substring_uses_grapheme_offsets_and_clamps_bounds() {
    let bytes = build(example("substring"), &[]).unwrap();
    let mut page = Page::open(&bytes);
    let input = "Ae\u{301}👩🏽‍💻🇺🇸Z";
    for (from, to, slice, suffix) in [
        (1, 4, "e\u{301}👩🏽‍💻🇺🇸", "e\u{301}👩🏽‍💻🇺🇸Z"),
        (-2, 1, "A", input),
        (2, 1, "", "👩🏽‍💻🇺🇸Z"),
        (4, 99, "Z", "Z"),
        (7, 99, "", ""),
    ] {
        page.handle("slice", &[Value::string(input), Int(from), Int(to)]);
        assert_eq!(
            page.get("result"),
            Value::list(vec![Value::string(slice), Value::string(suffix)])
        );
    }
}

#[test]
fn logical_operators_keep_the_type_of_their_operands() {
    assert_eq!(
        texts(example("logical operators")),
        ["Ada", "Hi, Ada", "3", "true"]
    );
    for (source, expected) in [
        (
            "func size(a: string, b: string) -> int = a || b\nText(str(size(\"a\", \"b\")))",
            "1:6: expected int, got string",
        ),
        (
            "func size(a: bool, b: bool) -> int = a && b\nText(str(size(true, false)))",
            "1:6: expected int, got bool",
        ),
        (
            "func flag(a: int, b: int) -> bool = a || b\nText(str(flag(1, 2)))",
            "1:6: expected bool, got int",
        ),
    ] {
        assert_eq!(error(source).to_string(), expected);
    }
}

#[test]
fn generic_functions_accept_list_literals_of_mixed_types() {
    assert_eq!(
        texts(example("mixed literals")),
        ["1 to 2.5", "none to 3", "3", "a b"]
    );
    assert_eq!(
        error(
            r#"func add<T>(items: [T], item: T) -> [T] = items + [item]
Text(join(add([1, "two"], 3), " "))"#,
        )
        .to_string(),
        "2:11: expected int, got string"
    );
}

#[test]
fn document_functions_do_not_take_the_type_of_the_builtin_they_replace() {
    assert_eq!(texts(example("builtin shadows")), ["4", "hey!", "2"]);
    assert_eq!(
        error("func twice(n: string) -> int = format(n)\nText(str(twice(\"a\")))").to_string(),
        "1:6: expected int, got string"
    );
}

#[test]
fn an_own_merge_record_function_is_not_checked_as_a_spread() {
    let bytes = build(example("mergeRecord"), &[]).unwrap();
    let mut page = Page::open(&bytes);
    page.handle("pick", &[]);
    assert_eq!(page.get("user"), value(r#"{"name":"Cy"}"#));
}

#[test]
fn named_slots_use_their_lexical_scope_and_defaults() {
    assert_eq!(
        texts(example("named slots")),
        ["Default!", "Caller5", "Caller", "Caller", "5"]
    );
}

#[test]
fn sort_keeps_string_order_and_mixed_number_coercion() {
    let bytes = build(example("mixed sort"), &[]).unwrap();
    let mut page = Page::open(&bytes);
    for (input, expected) in [
        (r#"["2","10","20","3"]"#, r#"["10","2","20","3"]"#),
        (r#"["10",2,20]"#, r#"[2,"10",20]"#),
    ] {
        page.handle("sortInput", &[value(input)]);
        assert_eq!(page.get("result"), value(expected));
    }
}

#[test]
fn imports_require_an_explicit_resolver() {
    assert_eq!(
        error(
            r#"import widgets from "./widgets.loom"
widgets.Tile()"#
        )
        .to_string(),
        "1:8: module imports require a resolver"
    );
}

#[test]
fn count_and_first_read_the_field_named_by_a_string() {
    assert_eq!(texts(example("count and first")), ["1", "Bo", "1"]);
}

#[test]
fn sort_by_field_keeps_ties_stable_and_uses_the_requested_field() {
    let bytes = build(example("sort by field"), &[]).unwrap();
    let mut page = Page::open(&bytes);
    let rows = value(r#"[{"rank":2,"name":"B"},{"rank":1,"name":"C"},{"rank":2,"name":"A"}]"#);
    let names = value(r#"["b",{"upper":"A","lower":"a"},"A","a","B"]"#);
    for (input, key, order) in [
        (&rows, "rank", &[1, 0, 2][..]),
        (&rows, "name", &[2, 0, 1]),
        (&value("[[2,3],[1]]"), "count", &[1, 0]),
        (&names, "upper", &[1, 2, 3, 0, 4]),
        (&names, "lower", &[1, 2, 3, 0, 4]),
    ] {
        page.handle("sortRows", &[input.clone(), Value::string(key)]);
        let items = input.as_list().unwrap();
        assert_eq!(
            page.get("result"),
            Value::list(order.iter().map(|&i: &usize| items[i].clone()).collect()),
            "{key}"
        );
    }
}

#[test]
fn sort_places_nil_keys_last_in_source_order() {
    let bytes = build(example("nil sort"), &[]).unwrap();
    let mut page = Page::open(&bytes);
    page.handle("sortValues", &[value("[3,null,1]")]);
    assert_eq!(page.get("result"), value("[1,3,null]"));
    let rows =
        value(r#"[{"rank":30},{"rank":10},{"name":"A"},{"rank":20},{"name":"B"},{"rank":5}]"#);
    for action in ["sortField", "sortLambda"] {
        page.handle(action, std::slice::from_ref(&rows));
        let items = rows.as_list().unwrap();
        assert_eq!(
            page.get("result"),
            Value::list([5, 1, 3, 0, 2, 4].map(|i| items[i].clone()).to_vec())
        );
    }
}

#[test]
fn component_defaults_keep_earlier_arguments_and_validate_literal_types() {
    let bytes = build(example("component defaults"), &[]).unwrap();
    let mut page = Page::open(&bytes);
    assert_eq!(page.texts(), ["Default!3P", "First!5A", "Custom4P"]);
    page.handle("change", &[]);
    assert_eq!(page.texts(), ["Default!3P", "Next!5A", "Custom4P"]);
    for (parameter, message) in [
        ("value: int = false", "3:1: expected int, got bool"),
        ("value: Tone = .other", "3:1: unknown case other on Tone"),
    ] {
        let source = format!(
            "enum Tone {{ plain }}\ncomponent Label({parameter}) {{ Text(value) }}\nLabel()"
        );
        assert_eq!(error(&source).to_string(), message);
    }
}

#[test]
fn component_default_lambdas_keep_the_locals_of_the_loop_around_the_call() {
    let bytes = build(example("default lambdas"), &[]).unwrap();
    let mut page = Page::open(&bytes);
    assert_eq!(page.texts(), ["0,1,2", "a0", "0", "b1"]);
    page.set("rows", value(r#"[{"id":"c","max":2}]"#));
    assert_eq!(page.texts(), ["0,1", "c0"]);
}

#[test]
fn a_let_closure_passed_through_a_component_parameter_can_be_called() {
    assert_eq!(texts(example("closure parameter")), ["#2"]);
}

#[test]
fn typed_records_and_enum_cases() {
    assert_eq!(texts(example("typed records")), ["Hello", "Unread"]);
    assert_eq!(
        error(
            r#"type Message { text: string }
state message: Message = ["text": "Hello"]
Text(message.missing)"#,
        )
        .to_string(),
        "3:14: unknown field missing on Message"
    );
}

#[test]
fn enum_cases_named_like_builtins_build_their_payload() {
    let declaration =
        "enum Act { none, replace(string), first(string), filter(int), open(string) }";
    let module = format!("{declaration}\nfunc swap(text) -> Act = Act.replace(text)");
    let modules = [("./acts.loom", module.as_str())];
    let body = r#"state act: Act = Act.first("hi")
state picked: Act = Act.none
func label(act: Act) = match(act, Act.first, text => "first " + text,
    match(act, Act.replace, text => "replace " + text,
    match(act, Act.filter, n => "filter " + str(n),
    match(act, Act.open, text => "open " + text, "none"))))
on pick() { picked = Act.filter(7) }
VStack {
    Text(label(act))
    Text(label(Act.replace("a")))
    Text(label(Act.open("b")))
    Text(label(picked))
    Text(["x", "y"].first())
}"#;
    let imported = format!("import \"./acts.loom\"\n{body}");
    for source in [
        imported.replace("Act.replace(\"a\")", "swap(\"a\")"),
        imported,
        format!("{declaration}\n{body}"),
        format!("{body}\n{declaration}"),
    ] {
        let bytes = build(&source, &modules).unwrap();
        let mut page = Page::open(&bytes);
        page.handle("pick", &[]);
        assert_eq!(
            page.texts(),
            ["first hi", "replace a", "open b", "filter 7", "x"],
            "{source}"
        );
    }
    assert_eq!(
        build(
            "import \"./acts.loom\"\nstate act: Act = Act.first(3)\nText(\"\")",
            &modules
        )
        .unwrap_err()
        .to_string(),
        "2:22: expected string, got int"
    );
    assert_eq!(
        Page::open(
            &build(
                r#"import "./acts.loom"
func open(kind, value) = "mine " + value
func wrap(value) = Act.replace(value)
VStack { Text(open("a", "b")); Text(match(wrap("c"), Act.replace, text => text, "none")) }"#,
                &modules
            )
            .unwrap()
        )
        .texts(),
        ["mine b", "c"]
    );
    let invalid = r#"import "./acts.loom"
func open(kind, value) = str(kind) + value
Text(str(open(Act, "b")))"#;
    assert_eq!(
        build(invalid, &modules).unwrap_err().to_string(),
        "3:15: unknown name Act"
    );
}

#[test]
fn enum_cases_named_like_builtins_without_a_payload_reject_a_value() {
    let declaration = "enum Act { first, open }";
    let modules = [("./acts.loom", declaration)];
    for (header, columns) in [
        ("import \"./acts.loom\"", [14, 10, 14]),
        (declaration, [10, 10, 10]),
    ] {
        for (member, column) in ["first", "open", "last"].into_iter().zip(columns) {
            let source = format!("{header}\nText(str(Act.{member}(\"hi\")))");
            assert_eq!(
                build(&source, &modules).unwrap_err().to_string(),
                format!("2:{column}: expected an enum case with one payload"),
                "{source}"
            );
        }
    }
    assert_eq!(
        Page::open(&build("import \"./acts.loom\"\nText(Act.first)", &modules).unwrap())
            .root_text(),
        "first"
    );
}

#[test]
fn enum_comparisons_check_shorthand_on_either_side() {
    let source = example("enum comparisons");
    let declarations = source.split_once("\nVStack").unwrap().0;
    assert_eq!(texts(source), ["yes", "yes"]);
    for (comparison, line, column) in [
        ("tab == .missing", 3, 13),
        (".missing != tab", 3, 6),
        ("tab ==\n  .missing", 4, 3),
        (".missing !=\n  tab", 3, 6),
    ] {
        let e = error(&format!("{declarations}\nText({comparison})"));
        assert_eq!(e.message, "unknown case missing on Tab");
        assert_eq!((e.line, e.column), (line, column));
    }
}

#[test]
fn functions_that_take_a_closure_keep_their_parameter_types() {
    assert_eq!(
        texts(example("closure types")),
        ["[Ann: Unread]", "a All", "Bo"]
    );
}

#[test]
fn functions_that_take_a_closure_keep_their_let_bindings() {
    let bytes = build(example("closure bindings"), &[]).unwrap();
    let mut page = Page::open(&bytes);
    assert_eq!(page.texts(), ["[Hi!]", "Bye!Bye!"]);
    page.set("name", Value::string("Hello"));
    assert_eq!(page.texts(), ["[Hello!]", "Bye!Bye!"]);
}

#[test]
fn standard_library_values_and_regex_bounds() {
    let bytes = build(example("stdlib"), &[]).unwrap();
    let page = Page::open(&bytes);
    assert_eq!(page.get("grouped"), value(r#"{"1":[1,3],"0":[2]}"#));
    assert_eq!(page.get("distinct"), value("[3,1,2]"));
    assert_eq!(page.get("pairs"), value(r#"[[1,"a"]]"#));
    assert_eq!(
        page.get("hash"),
        Value::string("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
    );
    assert_eq!(page.get("regex"), Bool(true));
    assert_eq!(page.get("bounded"), Bool(false));
    assert_eq!(page.get("rejected"), Null);
}

#[test]
fn group_by_failure_stays_a_value_for_fallbacks() {
    let bytes = build(example("groupBy fallback"), &[]).unwrap();
    let mut page = Page::open(&bytes);
    page.handle("run", &[]);
    assert_eq!(
        page.get("groups"),
        Value::Record(Record::from_pairs([("other".into(), page.get("rows"))]))
    );
    assert_eq!(page.get("text"), Value::string("Sections: 0"));
}

#[test]
fn sum_with_a_field_name_reads_the_entries_of_a_record() {
    let bytes = build(example("sum by field"), &[]).unwrap();
    let mut page = Page::open(&bytes);
    assert_eq!(page.texts(), ["8.5", "0", "005"]);
    page.set("votes", value(r#"{"yes":4}"#));
    assert_eq!(page.texts(), ["4", "0", "005"]);
}

#[test]
fn record_lambdas_keep_key_order_and_entry_values() {
    let bytes = build(example("record lambdas"), &[]).unwrap();
    let mut page = Page::open(&bytes);
    let rows = value(r#"{"delta":1,"beta":2,"alpha":2}"#);
    page.handle("process", &[rows.clone(), Int(2)]);
    assert_eq!(
        page.get("firstMatch"),
        value(r#"{"key":"alpha","value":2}"#)
    );
    assert_eq!(page.get("firstIndex"), Int(0));
    assert_eq!(page.get("names"), value(r#"["alpha","beta","delta"]"#));
    assert_eq!(
        page.get("ranked"),
        value(r#"[{"key":"delta","value":1},{"key":"alpha","value":2},{"key":"beta","value":2}]"#)
    );
    page.handle("process", &[rows, Int(0)]);
    assert_eq!(page.get("firstMatch"), Null);
    assert_eq!(page.get("firstIndex"), Int(-1));
}

#[test]
fn split_preserves_empty_fields_and_literal_unicode() {
    let bytes = build(example("split"), &[]).unwrap();
    let mut page = Page::open(&bytes);
    for (input, separator, expected) in [
        (",項目,,👩🏽‍💻,", ",", vec!["", "項目", "", "👩🏽‍💻", ""]),
        ("", ",", vec![""]),
        ("no delimiter 🌏", ",", vec!["no delimiter 🌏"]),
        ("a\r\nb\n", "\n", vec!["a\r", "b", ""]),
        ("1️⃣", "1", vec!["", "\u{fe0f}\u{20e3}"]),
        ("a::::b::", "::", vec!["a", "", "b", ""]),
        ("画面・・設定", "・", vec!["画面", "", "設定"]),
    ] {
        page.handle(
            "separate",
            &[Value::string(input), Value::string(separator)],
        );
        let result = page.get("result");
        assert_eq!(
            result
                .as_list()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap())
                .collect::<Vec<_>>(),
            expected
        );
    }
}

#[test]
fn modules_have_lexical_visibility_and_link_only_once() {
    let bytes = build(
        r#"import parts from "./parts.loom"
import shared from "./shared.loom"
state prefix = "Screen"
VStack { parts.Tile { Text(parts.label) }; Text(shared.formatTitle(prefix)) }"#,
        &[
            (
                "./shared.loom",
                r#"let prefix = "Module"
func formatTitle(value) = prefix + ": " + value"#,
            ),
            (
                "./parts.loom",
                r#"import "./shared.loom"
let label = "Shared"
func heading() = formatTitle(label)
component Tile(title = heading()) { Text(title); content }"#,
            ),
        ],
    )
    .unwrap();
    let page = Page::open(&bytes);
    let doc = page.0.document();
    assert_eq!(
        doc.slots
            .iter()
            .map(|s| doc.constants.string(s.name).unwrap())
            .collect::<Vec<_>>(),
        ["prefix"]
    );
    assert!(doc.functions.is_empty());
    assert_eq!(page.texts(), ["Module: Shared", "Shared", "Module: Screen"]);
}

#[test]
fn action_function_arguments_are_type_checked() {
    let valid = example("typed actions");
    let bytes = build(valid, &[]).unwrap();
    let mut page = Page::open(&bytes);
    page.handle("go", &[]);
    assert_eq!(page.get("title"), Value::string("Two"));
    for (invalid, message) in [
        (
            valid.replace(r#"["title": "Two"]"#, r#"["name": "Two"]"#),
            "5:35: unknown field name on Item",
        ),
        (
            valid.replace("item.title", "item.name"),
            "3:38: unknown field name on Item",
        ),
        (
            valid.replace("open(item: Item)", "open(item: Itme)"),
            "3:6: unknown type Itme",
        ),
    ] {
        assert_eq!(error(&invalid).to_string(), message);
    }
}

#[test]
fn typed_module_constants_are_type_checked() {
    for (module, message) in [
        ("let limit: int = \"ten\"", "1:5: expected int, got string"),
        (
            "type Item { title: string }\nlet limit: Item = [\"name\": \"One\"]",
            "2:5: unknown field name on Item",
        ),
        ("let limit: Itme = 1", "1:5: unknown type Itme"),
    ] {
        let error = build(
            r#"import parts from "./parts.loom"
Text(str(parts.limit))"#,
            &[("./parts.loom", module)],
        )
        .unwrap_err();
        assert_eq!(error.file.as_deref(), Some("./parts.loom"));
        assert_eq!(error.to_string(), message);
    }
}

#[test]
fn module_cycles_and_conflicting_exports_are_diagnosed() {
    let cycle = build(
        r#"import "./a.loom"
Text("entry")"#,
        &[
            ("./a.loom", "import \"./b.loom\""),
            ("./b.loom", "import \"./a.loom\""),
        ],
    )
    .unwrap_err();
    assert_eq!(cycle.file.as_deref(), Some("./b.loom"));
    assert_eq!(
        cycle.to_string(),
        "1:8: ./a.loom: module import cycle: ./a.loom → ./b.loom → ./a.loom"
    );
    assert_eq!(
        build(
            r#"import "./a.loom"
import "./b.loom"
Text("entry")"#,
            &[("./a.loom", "let same = 1"), ("./b.loom", "let same = 1")]
        )
        .unwrap_err()
        .to_string(),
        "2:8: ./b.loom: duplicate imported declaration same"
    );
}

#[test]
fn a_repeated_import_name_is_reported_where_it_is_written() {
    let e = build(
        r#"import kit from "./a.loom"
import kit

Text("entry")"#,
        &[("./a.loom", "let size = 1")],
    )
    .unwrap_err();
    assert_eq!(e.message, "duplicate import name kit");
    assert_eq!((e.line, e.column), (2, 8));
}

#[test]
fn sum_preserves_integer_overflow_and_mixed_values() {
    let bytes = build(example("sum"), &[]).unwrap();
    let mut page = Page::open(&bytes);
    for (items, expected) in [
        (vec![], Int(0)),
        (vec![Int(3), Int(-1), Int(4)], Int(6)),
        (vec![Int(3), Double(0.5), Int(4)], Double(7.5)),
        (
            vec![Int(2), Value::string(" items"), Int(3)],
            Value::string("2 items3"),
        ),
        (vec![Int(i64::MAX), Int(1), Int(-i64::MAX)], Double(0.0)),
    ] {
        page.handle("addValues", &[Value::list(items)]);
        assert_eq!(page.get("total"), expected);
    }
    page.handle("addFields", &[value(r#"[{"count":3},{"count":4}]"#)]);
    assert_eq!(page.get("total"), Int(7));
}

#[test]
fn sum_keeps_addition_order_and_resumes_at_the_first_non_number() {
    use loom_compiler::{
        BinaryOp, Builtin,
        Instr::{Binary, Call, Push},
    };
    use loom_tools::runner::values::compute;
    for items in [
        vec![Double(1e16), Int(1), Double(-1e16), Double(0.25)],
        vec![Int(i64::MAX), Int(1), Int(-i64::MAX), Double(0.5)],
        vec![Int(i64::MIN), Int(-1), Double(0.125)],
        vec![Int(3), Double(0.5), Int(4), Value::string(" kg"), Int(2)],
        vec![Double(0.5), Double(0.25), Bool(true), Double(0.5)],
        vec![Double(0.5), Int(1), Null, Int(2)],
        vec![Double(-0.0), Double(-0.0)],
    ] {
        let expected = items.iter().fold(Int(0), |a, b| {
            compute(vec![Push(a), Push(b.clone()), Binary(BinaryOp::Add)]).unwrap()
        });
        let actual = compute(vec![Push(Value::list(items)), Call(Builtin::Sum, 1)]).unwrap();
        assert_eq!(actual, expected);
        if let (Double(a), Double(b)) = (actual, expected) {
            assert_eq!(a.to_bits(), b.to_bits());
        }
    }
}

#[test]
fn slot_arity_missing_fallback_and_unknown_slots() {
    for (source, diagnostic) in [
        ("Panel()", "2:1: missing slot detail for Panel"),
        (
            "Panel { slot detail { Text(1) } }",
            "2:9: slot detail takes 1 parameters",
        ),
        (
            "Panel { slot detail(x) { Text(x) }; slot typo {} }",
            "2:37: unknown slot typo for Panel",
        ),
        (
            "Panel { slot detail(x, x) { Text(x) } }",
            "2:9: duplicate slot parameter x",
        ),
    ] {
        let declaration = "component Panel { VStack { slot detail(42) } }\n";
        assert_eq!(
            error(&format!("{declaration}{source}")).to_string(),
            diagnostic
        );
    }
}

#[test]
fn record_spreads_keep_field_order_and_diagnostics() {
    let base = "state base = [\"title\": \"Old\", \"note\": \"kept\"]\n";
    for source in [
        example("spread braces"),
        example("spread brackets"),
        example("spread ordered"),
    ] {
        assert_eq!(Page::open(&build(source, &[]).unwrap()).root_text(), "New");
    }
    build(example("spread limit"), &[]).unwrap();
    let segments = ["...base"; 16].join(", ");
    assert_eq!(
        error(&format!("{base}Text([{segments}, ...base])")).to_string(),
        "2:159: record spread needs 1…16 segments"
    );
    for (value, message) in [
        ("[...base, 1]", "2:17: expected ':'"),
        ("{...base, 1}", "2:17: expected ':'"),
        (
            "[title: 1, ...base, 2]",
            "2:27: record spread entries need key: value",
        ),
        (
            "[1, ...base]",
            "2:10: record spread cannot mix with list items",
        ),
    ] {
        assert_eq!(error(&format!("{base}Text({value})")).to_string(), message);
    }
}

#[test]
fn record_spread_in_braces_is_an_argument() {
    for source in [
        example("argument named"),
        example("argument positional"),
        example("argument brackets"),
    ] {
        assert_eq!(
            Page::open(&build(source, &[]).unwrap()).root_text(),
            "New kept"
        );
    }
}

#[test]
fn record_spread_replaces_existing_fields_and_preserves_shape_rules() {
    let bytes = build(example("spread replacement"), &[]).unwrap();
    let mut page = Page::open(&bytes);
    let base = value(r#"{"done":false,"label":"sample"}"#);
    let replacement = value(r#"{"done":true,"label":"replacement"}"#);
    for (patch, expected) in [
        (
            value(r#"{"done":true}"#),
            value(r#"{"done":true,"label":"sample"}"#),
        ),
        (
            value(r#"{"done":null}"#),
            value(r#"{"done":null,"label":"sample"}"#),
        ),
        (replacement.clone(), replacement),
        (
            value(r#"{"rank":1}"#),
            value(r#"{"done":false,"label":"sample","rank":1}"#),
        ),
        (Null, base.clone()),
    ] {
        page.handle("update", &[base.clone(), patch]);
        assert_eq!(page.get("output"), expected);
    }
    let full = Record::from_pairs((0..256).map(|i| (format!("item{i}").into(), Int(i))));
    page.handle("update", &[Value::Record(full), value(r#"{"extra":1}"#)]);
    assert_eq!(page.get("output"), Null);
}

#[test]
fn lists_and_dictionaries_of_values_pass_as_optional_ones() {
    assert_eq!(
        texts(example("optional collections")),
        ["a,b", "c,d", "-,-", "Ann", "1"]
    );
    assert_eq!(
        error(
            r#"state notes: [string?] = ["a", nil]
func shown(notes: [string]) = join(notes, ",")
Text(shown(notes))"#
        )
        .to_string(),
        "3:6: expected [string], got [string?]"
    );
    assert_eq!(
        error(
            r#"state sizes: [int] = [1]
func shown(notes: [string?]) = join(notes, ",")
Text(shown(sizes))"#
        )
        .to_string(),
        "3:6: expected [string?], got [int]"
    );
}

#[test]
fn typed_assignments_and_lambda_fields() {
    let source = example("typed lambdas");
    let header = source.split_once("\nText(").unwrap().0;
    assert_eq!(texts(source), ["Hello"]);
    for (source, diagnostic) in [
        (
            "Text(map(messages, item => item.typo))",
            "5:33: unknown field typo on Message",
        ),
        (
            "Button(\"Bad\") { messages[0].date = \"today\" }",
            "5:17: expected int, got string",
        ),
        (
            "Button(\"Bad\") { messages.append([\"date\": 100]) }",
            "5:17: missing field text on Message",
        ),
        (
            "Text(tab == .typo ? 1 : 0)",
            "5:13: unknown case typo on Tab",
        ),
        ("Text(Tab.typo)", "5:10: unknown case typo on Tab"),
    ] {
        assert_eq!(
            error(&format!("{header}\n{source}")).to_string(),
            diagnostic
        );
    }
}

#[test]
fn records_in_unannotated_locals_fit_declared_types() {
    let bytes = build(example("unannotated locals"), &[]).unwrap();
    let mut page = Page::open(&bytes);
    let expected = |count, rows: &[&str]| {
        let mut text = vec![format!("{count} in total")];
        text.extend(["Forwarded", "Listed", "Sample"].map(String::from));
        text.extend(rows.iter().map(|s| s.to_string()));
        text
    };
    assert_eq!(page.texts(), expected(1, &["Hello"]));
    for (event, arg, want) in [
        ("add", Value::string("New"), expected(2, &["Hello", "New"])),
        (
            "addAll",
            value(r#"["Third","Fourth"]"#),
            expected(4, &["Hello", "New", "Third", "Fourth"]),
        ),
        ("replace", Value::string("Edited"), expected(1, &["Edited"])),
    ] {
        page.handle(event, &[arg]);
        assert_eq!(page.texts(), want);
    }
    page.handle("save", &[Value::string("Later")]);
    assert_eq!(
        page.get("drafts"),
        value(r#"{"reply":{"id":"9","text":"Later"}}"#)
    );
}

#[test]
fn record_and_declared_record_types_fit_each_other() {
    let source = example("declared records");
    let header = source.split_once("on inspect()").unwrap().0;
    let bytes = build(source, &[]).unwrap();
    let mut page = Page::open(&bytes);
    assert_eq!(page.texts(), ["1970", "down,up", ""]);
    page.handle("inspect", &[]);
    assert_eq!(page.texts(), ["1970", "down,up", "id,text"]);
    for (statement, diagnostic) in [
        (
            "message = [\"id\": \"2\"]",
            "14:5: missing field text on Message",
        ),
        (
            "message = [\"id\": \"2\", \"typo\": text]",
            "14:5: unknown field typo on Message",
        ),
        ("message.text = edited", "14:5: expected string, got record"),
        ("names = edited", "14:5: expected [int: string], got record"),
        ("tab = edited", "14:5: expected Tab, got record"),
        ("details = tab", "14:5: expected record, got Tab"),
        ("details = latest", "14:5: expected record, got Message?"),
        (
            "message.text = framed(edited, title => title)",
            "11:60: unknown field typo on Message",
        ),
    ] {
        let source = format!(
            "{header}on edit(text) {{\n    let edited = [\"id\": \"2\", \"text\": text]\n    {statement}\n}}\nText(\"\")"
        );
        assert_eq!(error(&source).to_string(), diagnostic);
    }
}

#[test]
fn an_unannotated_local_fits_a_type_imported_from_a_module() {
    for (declaration, row) in [
        ("import ui from \"./ui.loom\"", "ui.NoteRow"),
        ("import \"./ui.loom\"", "NoteRow"),
    ] {
        let source = format!(
            r#"{declaration}
VStack {{
    let draft = ["text": "Draft"]
    {row}(note: draft)
}}"#
        );
        assert_eq!(
            Page::open(
                &build(
                    &source,
                    &[(
                        "./ui.loom",
                        r#"type Note { text: string }
component NoteRow(note: Note) { Text(note.text) }"#
                    )]
                )
                .unwrap()
            )
            .texts(),
            ["Draft"]
        );
    }
}

#[test]
fn typed_member_checks_through_a_record_subscript() {
    let source = example("typed subscript");
    let header = source.split_once("\nText(").unwrap().0;
    assert_eq!(texts(source), ["Hello"]);
    assert_eq!(
        error(&format!("{header}\nText(envelope[\"message\"].typo)")).to_string(),
        "4:26: unknown field typo on Message"
    );
}

#[test]
fn an_untyped_state_shadows_an_enum_name_in_expressions() {
    assert_eq!(texts(example("shadowed enum")), ["From state"]);
}

#[test]
fn formatting_encoding_and_extreme_inputs_are_bounded() {
    let bytes = build(example("format limits"), &[]).unwrap();
    let page = Page::open(&bytes);
    assert_eq!(page.get("chunks"), value("[[1,2],[3]]"));
    assert_eq!(page.get("padding"), Value::string("aba1"));
    assert_eq!(page.get("number"), Int(5));
    assert_eq!(page.get("encoded"), Value::string("héllo"));
    assert_eq!(page.get("regex"), Bool(true));
    assert_eq!(page.get("oversized"), Null);
    assert_eq!(page.get("patternLimit"), Null);
    assert_eq!(
        page.get("identifier")
            .as_str()
            .unwrap()
            .split('-')
            .map(str::len)
            .collect::<Vec<_>>(),
        [8, 4, 4, 4, 12]
    );
    assert_eq!(page.texts(), ["3:bb:%"]);
}

#[test]
fn base64_decode_across_output_chunks() {
    let bytes = build(example("base64"), &[]).unwrap();
    let mut page = Page::open(&bytes);
    use loom_tools::overrides::record::base64;
    for size in [0, 1, 2, 3071, 3072, 3073, 6145] {
        let bytes: Vec<_> = (0..size).map(|i| b'A' + (i % 26) as u8).collect();
        page.handle("decode", &[Value::string(&base64(&bytes))]);
        assert_eq!(
            page.get("result"),
            Value::string(std::str::from_utf8(&bytes).unwrap())
        );
    }
    let prefix = base64(&[b'A'; 3072]);
    for suffix in ["A", "A===", "AA=A", "AA!A", "AB==", "AAB="] {
        page.handle("decode", &[Value::string(&format!("{prefix}{suffix}"))]);
        assert_eq!(page.get("result"), Null);
    }
}

#[test]
fn format_preserves_unicode_and_placeholder_ordering() {
    let bytes = build(example("format order"), &[]).unwrap();
    let mut page = Page::open(&bytes);
    for (template, expected) in [
        ("👩🏽‍💻 %2$@ / %d · e\u{301} {1} %%", "👩🏽‍💻 9 / 7 · e\u{301} 9 %"),
        ("%.0f %8$d {7} {0000} {}", "%.0f %8$d {7} {0000} {}"),
        ("%@/%@/%@", "7/9/%@"),
        ("ページ 👩🏽‍💻", "ページ 👩🏽‍💻"),
    ] {
        page.handle("render", &[Value::string(template), Int(7), Int(9)]);
        assert_eq!(
            page.get("output"),
            Value::list(vec![Value::string(expected); 2])
        );
    }
}

#[test]
fn regex_programs_keep_scalar_pattern_identity_and_capture_mode() {
    let bytes = build(example("regex"), &[]).unwrap();
    let mut page = Page::open(&bytes);
    for (handler, pattern, expected) in [
        ("matches", "^(K)$", Bool(true)),
        ("matches", "^(K)$", Bool(false)),
        ("capture", "^(K)$", value(r#"["K"]"#)),
        ("capture", "^(K)$", value("[]")),
    ] {
        page.handle(handler, &[Value::string("K"), Value::string(pattern)]);
        assert_eq!(page.get("result"), expected);
    }
    page.handle(
        "matches",
        &[Value::string(&"K".repeat(4097)), Value::string("^(K)$")],
    );
    assert_eq!(page.get("result"), Null);
}

#[test]
fn imported_generic_parameter_can_shadow_module_type() {
    let modules = [(
        "./tools.loom",
        r#"type Item { label: string }
func identity<Item>(value: Item) -> Item {
    let copy: Item = value
    return copy
}
func first<Item>(values: [Item]) -> Item = values[0]
func label(item: Item) -> string = item.label"#,
    )];
    let control = r#"import tools from "./tools.loom"; Text(tools.label(["label": "Record"]))"#;
    assert_eq!(
        Page::open(&build(control, &modules).unwrap()).root_text(),
        "Record"
    );
    let source = r#"import tools from "./tools.loom"
VStack { Text(tools.identity("Generic")); Text(tools.first(["List"])); Text(tools.label(["label": "Record"])) }"#;
    assert_eq!(
        Page::open(&build(source, &modules).unwrap()).texts(),
        ["Generic", "List", "Record"]
    );
}

#[test]
fn a_generic_parameter_accepts_an_imported_type_under_both_of_its_names() {
    assert_eq!(
        Page::open(
            &build(
                r#"import "./notes.loom"
state saved: Note = ["text": "Saved"]
func pick<T>(first: T, second: T) -> T = second
VStack {
    Text(pick(saved, draft()).text)
    Text(pick(draft(), saved).text)
}"#,
                &[(
                    "./notes.loom",
                    r#"type Note { text: string }
func draft() -> Note = ["text": "Draft"]"#
                )]
            )
            .unwrap()
        )
        .texts(),
        ["Draft", "Saved"]
    );
}

#[test]
fn imported_function_keeps_generic_keys_and_values_distinct_from_qualified_types() {
    let modules = [
        (
            "./helpers.loom",
            r#"import schema from "./schema.loom"
type Key { id: int }
type Item { label: string }
func pick<Key, Item>(key: Key, fallback: Item, groups: [Key: [Item]?], row: schema.Item) -> Item {
    let entries: [Key: [Item]?] = groups
    return row.active ? entries[key][0] : fallback
}"#,
        ),
        ("./schema.loom", "type Item { active: bool }"),
    ];
    let source = r#"import helpers from "./helpers.loom"
Text(helpers.pick("active", "Empty", ["active": ["Shown"]], ["active": true]))"#;
    assert_eq!(
        Page::open(&build(source, &modules).unwrap()).root_text(),
        "Shown"
    );
    let invalid = source.replace(r#"["active": true]"#, r#"["label": "Wrong"]"#);
    assert_eq!(
        build(&invalid, &modules).unwrap_err().to_string(),
        "2:6: unknown field label on Item"
    );
}

#[test]
fn a_type_parameter_takes_the_wider_type_of_its_arguments() {
    let source = example("wider type");
    let declarations = source.split_once("\nVStack").unwrap().0;
    let bytes = build(source, &[]).unwrap();
    let mut page = Page::open(&bytes);
    assert_eq!(page.texts(), ["1", "1", "2.5", "0.5", "0", "1.5 pt"]);
    page.set("progress", Double(0.25));
    assert_eq!(page.texts(), ["0.25", "0.25", "2.5", "0.5", "0", "0.25 pt"]);
    for (expression, message) in [
        (
            "half(orElse(limit, progress))",
            "13:10: expected int, got double",
        ),
        (
            "half(orElse(progress, limit))",
            "13:10: expected int, got double",
        ),
        (
            "orElse(limit, \"one\")",
            "13:10: type parameter T is both int and string",
        ),
    ] {
        assert_eq!(
            error(&format!("{declarations}\nText(str({expression}))")).to_string(),
            message
        );
    }
}

#[test]
fn a_type_parameter_takes_the_element_type_beside_an_empty_list() {
    let source = example("empty lists");
    assert_eq!(texts(source), ["[]", "[]", "[1]", "One"]);
    for (view, message) in [
        (
            "Text(str(second([1], [\"b\"])))",
            "13:10: type parameter T is both [int] and [string]",
        ),
        (
            "Text(str(second([1], [1, \"b\"])))",
            "13:10: expected int, got string",
        ),
        (
            "Text(second([], notes)[0].title)",
            "13:27: unknown field title on Note",
        ),
    ] {
        assert_eq!(error(&format!("{source}\n{view}")).to_string(), message);
    }
}
