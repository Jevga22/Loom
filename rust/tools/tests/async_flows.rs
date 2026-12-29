#![forbid(unsafe_code)]

mod language;

use loom_compiler::{
    ActionOp, CompileError, Document, ModuleSource, Trust as CompilerTrust, Value, json,
    libraries::{Libraries, Library},
};
use loom_runtime::{
    binary::DecodeProfile,
    document::decode,
    host::{Binding, Effect, Kind},
    model::Trust,
    session::{Event, Input, Session},
};
use loom_tools::runner::values::export;

fn build(
    source: &str,
    trust: CompilerTrust,
    module: Option<&str>,
) -> Result<Document, CompileError> {
    let mut libs = Libraries::standard();
    libs.declare(
        Library::from_json(
            r#"{"name":"api","functions":[
 {"name":"fetch","parameters":["id"],"kind":"async"},
 {"name":"send","parameters":["amount"],"kind":"async","access":"user"},
 {"name":"confirm","parameters":["title","text"],"kind":"async","access":"user"},
 {"name":"note","parameters":["value"],"kind":"action"},
 {"name":"missing","kind":"async"}
 ]}"#,
        )
        .unwrap(),
    );
    let resolve = |path: &str, _: Option<&str>| {
        Ok(ModuleSource {
            id: path.into(),
            text: module.unwrap().into(),
        })
    };
    language::compile(
        source,
        trust,
        &libs,
        module.map(|_| &resolve as loom_compiler::Resolver<'_>),
    )
}

fn program(source: &str) -> Vec<u8> {
    build(source, CompilerTrust::App, None)
        .unwrap()
        .encoded()
        .unwrap()
}

fn open(bytes: &[u8], trust: Trust) -> Session<'_> {
    let binding = |name, access, n| Binding {
        name,
        kind: Kind::Async,
        access,
        min_arguments: n,
        max_arguments: n,
        replies: &[],
    };
    let bindings = [
        binding("api.fetch", Trust::Untrusted, 1),
        binding("api.confirm", Trust::User, 2),
    ];
    if trust == Trust::App {
        Session::open_with_host(
            decode(bytes, DecodeProfile::Standard).unwrap(),
            trust,
            &[],
            &bindings,
        )
        .unwrap()
    } else {
        Session::open_restricted(bytes, trust, &[], &bindings).unwrap()
    }
}

fn handle(page: &mut Session<'_>, name: &str) {
    assert!(page.has_handler(name), "{name}");
    page.step(&[Event::Handler(name, &[])]).unwrap();
}

fn set(page: &mut Session<'_>, name: &str, value: i64) {
    let slot = language::slot(page, name);
    page.step(&[Event::Set(slot, Input::Int(value))]).unwrap();
    assert!(page.effects().is_empty());
}

fn call(page: &Session<'_>, name: &str, expected: &str) -> u64 {
    let [
        Effect::Await {
            request,
            branch: 0,
            function,
            args,
            ..
        },
    ] = page.effects()
    else {
        panic!(
            "expected exactly one call to {name}, got {:?}",
            page.effects()
        )
    };
    let doc = page.document();
    assert_eq!(
        doc.constants.string(doc.functions[*function as usize]),
        Some(name)
    );
    let actual = Value::list(
        args.iter()
            .map(|&v| export(page.values(), v).unwrap())
            .collect(),
    );
    assert_eq!(actual, json::parse(expected).unwrap());
    *request
}

fn reply(page: &mut Session<'_>, request: u64, answer: Result<Input<'_>, Input<'_>>) {
    page.step(&[Event::Reply {
        request,
        branch: 0,
        answer,
    }])
    .unwrap();
}

fn check(page: &Session<'_>, name: &str, expected: &str) {
    assert_eq!(page.pending_awaits().len(), 0);
    assert!(page.effects().is_empty(), "{:?}", page.effects());
    assert_eq!(
        language::state(page, name),
        json::parse(expected).unwrap(),
        "{name}"
    );
}

#[test]
fn plain_functions_of_lets_and_returns_may_await() {
    let source = r#"import api
state out = []
func user(id) {
    let answer = await api.fetch(id)
    return answer
}
func again(id) { return await api.fetch(id) }
func confirmed(title) {
    if await api.confirm(title, "") { return "yes" } else { return "no" }
}
func caption(id) {
    let shown = "<\(await user(id))>"
    return shown
}
func double(n) {
    let twice = n * 2
    return twice
}
on go() { out = [await user(1), await again(2), await confirmed("Delete?"), await confirmed("Leave?"), await caption(double(2))] }
Text(str(double(4)))"#;
    let bytes = build(source, CompilerTrust::User, None)
        .unwrap()
        .encoded()
        .unwrap();
    let mut page = open(&bytes, Trust::User);
    assert_eq!(language::text(&page, 0), "8");
    handle(&mut page, "go");
    for (name, args, answer) in [
        ("api.fetch", "[1]", Input::Text("user 1")),
        ("api.fetch", "[2]", Input::Text("user 2")),
        ("api.confirm", r#"["Delete?",""]"#, Input::Bool(true)),
        ("api.confirm", r#"["Leave?",""]"#, Input::Bool(false)),
        ("api.fetch", "[4]", Input::Text("user 4")),
    ] {
        let id = call(&page, name, args);
        reply(&mut page, id, Ok(answer));
    }
    check(&page, "out", r#"["user 1","user 2","yes","no","<user 4>"]"#);
}

#[test]
fn awaited_library_calls_use_the_imports_of_their_own_module() {
    let document = |root: &str, module: &str| {
        let source = r#"\(root)
import ui from "./ui.loom"
state chosen = ""
VStack { ui.Picker(selected: $chosen) }"#
            .replace("\\(root)", root);
        let ui = r#"\(module)
component Picker(selected) {
    Button("pick") {
        let next = await api.fetch(1)
        await api.fetch(2)
        selected = next
    }.id("pick")
}"#
        .replace("\\(module)", module);
        build(&source, CompilerTrust::App, Some(&ui))
    };
    document("", "import api").unwrap();
    let error = document("import api", "").unwrap_err();
    assert_eq!(error.file.as_deref(), Some("./ui.loom"));
    assert_eq!(error.to_string(), "4:20: add `import api` to use api.fetch");
}

#[test]
fn exclusive_branch_locals_leave_outer_slots_intact() {
    let doc = build(
        r#"state output = []
exclusive on go(input) {
    var base = input
    if true {
        let branch = 11
        base += branch
    }
    withAnimation(0.1) {
        let animated = 22
        output.append(animated)
    }
    let after = 33
    output.append(base)
    output.append(after)
}
Text("ok")"#,
        CompilerTrust::App,
        None,
    )
    .unwrap();
    let ops = &doc.actions[doc.handlers[0].action as usize].ops;
    assert!(ops.iter().any(|op| matches!(op, ActionOp::SetLocal { .. })));
    assert!(!ops.iter().any(|op| matches!(op, ActionOp::Bind { .. })));
    let bytes = doc.encoded().unwrap();
    let mut page = open(&bytes, Trust::Untrusted);
    assert!(page.has_handler("go"));
    page.step(&[Event::Handler("go", &[Input::Int(1)])])
        .unwrap();
    check(&page, "output", "[22,12,33]");
}

#[test]
fn operands_before_await_observe_earlier_state() {
    let bytes = program(
        r#"import api
state counter = 0
state result = nil
on binary() { result = counter + await api.fetch(0) }
on list() { result = [counter, await api.fetch(0), counter] }
on args() { result = await api.confirm(counter, await api.fetch(0)) }
Text("ok")"#,
    );
    let mut page = open(&bytes, Trust::App);
    for handler in ["binary", "list", "args"] {
        set(&mut page, "counter", 10);
        handle(&mut page, handler);
        let id = call(&page, "api.fetch", "[0]");
        set(&mut page, "counter", 40);
        reply(&mut page, id, Ok(Input::Int(2)));
        match handler {
            "binary" => check(&page, "result", "12"),
            "list" => check(&page, "result", "[10,2,40]"),
            _ => {
                let confirm = call(&page, "api.confirm", "[10,2]");
                reply(&mut page, confirm, Ok(Input::Bool(true)));
                check(&page, "result", "true");
            }
        }
    }
}

#[test]
fn awaited_index_runs_once() {
    let bytes = program(
        r#"import api
state rows = [["n": 1, "on": false, "tags": ["a"]], ["n": 5, "on": false, "tags": ["b", "c"]]]
state counts = [1, 2]
on compound() { rows[await api.fetch(0)].n += 1 }
on interpolated() { rows["\(await api.fetch(0))" == "1" ? 1 : 0].n += 1 }
on toggle() { rows[await api.fetch(0)].on.toggle() }
on append() { rows[await api.fetch(0)].tags.append("d") }
on remove() { rows[await api.fetch(0)].tags.remove(at: 0) }
on element() { counts[await api.fetch(0)] *= 10 }
Text("ok")"#,
    );
    let mut page = open(&bytes, Trust::App);
    for name in [
        "compound",
        "interpolated",
        "toggle",
        "append",
        "remove",
        "element",
    ] {
        handle(&mut page, name);
        let id = call(&page, "api.fetch", "[0]");
        reply(&mut page, id, Ok(Input::Int(1)));
        assert_eq!(page.pending_awaits().len(), 0, "{name}");
        assert!(page.effects().is_empty(), "{name}");
    }
    check(&page, "counts", "[1,20]");
    check(
        &page,
        "rows",
        r#"[{"n":1,"on":false,"tags":["a"]},{"n":7,"on":true,"tags":["c","d"]}]"#,
    );
}

#[test]
fn awaited_changes_of_a_field_list_keep_changes_made_while_waiting() {
    let bytes = program(
        r#"import api
state plain = ["a", "b"]
state note = ["tags": ["a", "b"]]
state rows = [["tags": ["a", "b"]]]
on append() { plain.append(await api.fetch(0)) }
on appendField() { note.tags.append(await api.fetch(0)) }
on appendRow() { rows[0].tags.append(await api.fetch(0)) }
on remove() { plain.remove(at: await api.fetch(0)) }
on removeField() { note.tags.remove(at: await api.fetch(0)) }
on removeRow() { rows[0].tags.remove(at: await api.fetch(0)) }
on meanwhile() { plain.append("new"); note.tags.append("new"); rows[0].tags.append("new") }
Text("ok")"#,
    );
    for (handlers, answer, tags) in [
        (
            ["append", "appendField", "appendRow"],
            Input::Text("late"),
            r#"["a","b","new","late"]"#,
        ),
        (
            ["remove", "removeField", "removeRow"],
            Input::Int(0),
            r#"["b","new"]"#,
        ),
    ] {
        for name in handlers {
            let mut page = open(&bytes, Trust::App);
            handle(&mut page, name);
            let id = call(&page, "api.fetch", "[0]");
            handle(&mut page, "meanwhile");
            assert!(page.effects().is_empty());
            reply(&mut page, id, Ok(answer));
            match name {
                "append" | "remove" => check(&page, "plain", tags),
                "appendField" | "removeField" => {
                    check(&page, "note", &format!(r#"{{"tags":{tags}}}"#))
                }
                _ => check(&page, "rows", &format!(r#"[{{"tags":{tags}}}]"#)),
            }
        }
    }
}

#[test]
fn awaited_compound_changes_keep_changes_made_while_waiting() {
    let bytes = program(
        r#"import api
state total = 10
state cart = ["total": 10]
state rows = [["n": 10], ["n": 50]]
state counts = [10, 50]
state row = 0
on slot() { total += await api.fetch(0) }
on field() { cart.total += await api.fetch(0) }
on rowField() { rows[row].n += await api.fetch(0) }
on element() { counts[row] -= 0 - await api.fetch(0) }
on local() { var sum = 10; sum += await api.fetch(0); total += sum - 10 }
Text("ok")"#,
    );
    for name in ["slot", "field", "rowField", "element", "local"] {
        let mut page = open(&bytes, Trust::App);
        handle(&mut page, name);
        let first = call(&page, "api.fetch", "[0]");
        handle(&mut page, name);
        let second = call(&page, "api.fetch", "[0]");
        set(&mut page, "row", 1);
        assert_eq!(page.pending_awaits().len(), 2);
        reply(&mut page, second, Ok(Input::Int(5)));
        assert!(page.effects().is_empty());
        reply(&mut page, first, Ok(Input::Int(2)));
        match name {
            "slot" | "local" => check(&page, "total", "17"),
            "field" => check(&page, "cart", r#"{"total":17}"#),
            "rowField" => check(&page, "rows", r#"[{"n":17},{"n":50}]"#),
            _ => check(&page, "counts", "[17,50]"),
        }
    }
}

#[test]
fn state_reads_after_await_see_current_state() {
    let bytes = program(
        r#"import api
state counter = 10
state snapshot = ""
on run() {
    let before = counter
    let delta = await api.fetch(1)
    snapshot = "\(before)->\(counter)+\(delta)"
}
Text(snapshot)"#,
    );
    let mut page = open(&bytes, Trust::App);
    handle(&mut page, "run");
    assert_eq!(page.pending_awaits().len(), 1);
    let id = call(&page, "api.fetch", "[1]");
    set(&mut page, "counter", 42);
    reply(&mut page, id, Ok(Input::Int(3)));
    check(&page, "snapshot", r#""10->42+3""#);
    assert_eq!(language::text(&page, 0), "10->42+3");
}

#[test]
fn try_catch_nested_and_uncaught_abort() {
    let bytes = program(
        r#"import api
state log = []
on runCaught() {
    try {
        let a = await api.fetch(3)
        log.append(a)
        try {
            let b = await api.fetch(-1)
            log.append(b)
        } catch e1 {
            log.append("inner:" + str(e1))
            let c = await api.fetch(-2)
            log.append(c)
        }
        log.append("never")
    } catch e2 {
        log.append("outer:" + str(e2))
    }
    log.append("after")
}
on runUncaught() {
    let x = await api.fetch(-9)
    log.append("should-not-run:" + str(x))
}
Text("ok")"#,
    );
    let mut page = open(&bytes, Trust::App);
    handle(&mut page, "runCaught");
    for (arg, answer) in [
        ("[3]", Ok(Input::Int(6))),
        ("[-1]", Err(Input::Text("boom:-1"))),
        ("[-2]", Err(Input::Text("boom:-2"))),
    ] {
        let id = call(&page, "api.fetch", arg);
        reply(&mut page, id, answer);
    }
    let expected = r#"[6,"inner:boom:-1","outer:boom:-2","after"]"#;
    check(&page, "log", expected);
    handle(&mut page, "runUncaught");
    let id = call(&page, "api.fetch", "[-9]");
    reply(&mut page, id, Err(Input::Text("boom:-9")));
    check(&page, "log", expected);
}

#[test]
fn async_func_helpers_and_short_circuit_operators() {
    let bytes = program(
        r#"import api
state out = nil
async func load(x) {
    if x < 0 { return "neg" }
    let a = await api.fetch(x)
    return a ?? -1
}
on go() {
    let r1 = false && await api.fetch(100)
    let r2 = true || await api.fetch(200)
    let r3 = "present" ?? await api.fetch(300)
    let r4 = false ? await api.fetch(400) : await api.fetch(4)
    let r5 = await load(-5)
    let r6 = await load(5)
    let r7 = await load(0)
    out = [r1, r2, r3, r4, r5, r6, r7]
}
Text("ok")"#,
    );
    let mut page = open(&bytes, Trust::App);
    handle(&mut page, "go");
    for (args, answer) in [
        ("[4]", Input::Int(12)),
        ("[5]", Input::Int(15)),
        ("[0]", Input::Null),
    ] {
        let id = call(&page, "api.fetch", args);
        reply(&mut page, id, Ok(answer));
    }
    check(&page, "out", r#"[false,true,"present",12,"neg",15,-1]"#);
}
