#![forbid(unsafe_code)]

mod language;

use loom_compiler::{
    ActionOp, CompileError, Document, Trust, json,
    libraries::{Libraries, Library},
};
use loom_runtime::{
    model,
    session::{Event, Session},
};
use std::collections::HashSet;

fn build(source: &str, trust: Trust) -> Result<Document, CompileError> {
    let mut libs = Libraries::standard();
    libs.declare(
        Library::from_json(
            r#"{"name":"api","functions":[
 {"name":"fetch","parameters":["id"],"kind":"async"},
 {"name":"send","parameters":["amount"],"kind":"async","access":"user"},
 {"name":"secret","kind":"async","access":"app"},
 {"name":"ping","kind":"action"},
 {"name":"calc","parameters":["x"],"kind":"pure"},
 {"name":"confirm","parameters":["event","title","text"],"kind":"action","access":"user"},
 {"name":"confirm","parameters":["title","text"],"kind":"async","access":"user"}
 ]}"#,
        )
        .unwrap(),
    );
    language::compile(source, trust, &libs, None)
}

fn rejects(source: &str, expected: &str) {
    assert_eq!(
        build(source, Trust::App).unwrap_err().to_string(),
        expected,
        "{source}"
    );
}

fn run(source: &str, handler: &str, check: impl FnOnce(&Session<'_>)) {
    let bytes = build(source, Trust::App).unwrap().encoded().unwrap();
    let mut page = Session::open_restricted(&bytes, model::Trust::Untrusted, &[], &[]).unwrap();
    assert!(page.has_handler(handler));
    page.step(&[Event::Handler(handler, &[])]).unwrap();
    check(&page);
}

fn shows(source: &str, expected: &str) {
    run(source, "go", |page| {
        assert_eq!(language::text(page, 0), expected, "{source}");
    });
}

#[test]
fn field_assignments_use_the_type_of_the_record_they_change() {
    let declarations = r#"type Person { name: string }
type Sound { volume: int }
type Settings { sound: Sound, limits: [string: int] }
state people: [string: Person] = [:]
state scores: [string: int] = ["ann": 1]
state settings: Settings = ["sound": ["volume": 1], "limits": ["day": 1]]
"#;
    run(
        &[
            declarations,
            r#"on change() {
    people.ann = ["name": "Ann"]
    people["ann"].name = "Anna"
    scores.ann += 2
    settings["sound"].volume = 3
    settings["limits"].day = 4
}
Text("")"#,
        ]
        .concat(),
        "change",
        |page| {
            for (name, expected) in [
                ("people", r#"{"ann":{"name":"Anna"}}"#),
                ("scores", r#"{"ann":3}"#),
                ("settings", r#"{"sound":{"volume":3},"limits":{"day":4}}"#),
            ] {
                assert_eq!(language::state(page, name), json::parse(expected).unwrap());
            }
        },
    );
    for (mutation, expected) in [
        ("people.ann = \"Ann\"", "7:15: expected Person, got string"),
        ("scores.ann = \"high\"", "7:15: expected int, got string"),
        (
            "settings[\"sound\"].volume = \"high\"",
            "7:15: expected int, got string",
        ),
        (
            "settings[\"sound\"].sound = 1",
            "7:15: unknown field sound on Sound",
        ),
        (
            "settings[\"voice\"].volume = 1",
            "7:15: use a declared field to update Settings",
        ),
    ] {
        rejects(
            &format!("{declarations}on change() {{ {mutation} }}\nText(\"\")"),
            expected,
        );
    }
}

#[test]
fn typed_state_mutations_after_await() {
    let source = |mutation: &str| {
        format!(
            r#"import api
type Item {{ count: int }}
state n: int = 0
state numbers: [int] = [1]
state item: Item = ["count": 1]
state items: [Item] = []
Button("Go") {{
    await api.fetch(1)
    {mutation}
}}"#
        )
    };
    for (mutation, expected) in [
        ("n = \"bad\"", "9:5: expected int, got string"),
        ("n += \"bad\"", "9:5: expected int, got string"),
        ("n.toggle()", "9:5: expected int, got bool"),
        ("numbers.append(\"bad\")", "9:5: expected int, got string"),
        ("numbers[0] = \"bad\"", "9:5: expected int, got string"),
        ("item.count = \"bad\"", "9:5: expected int, got string"),
        ("items[0].count = \"bad\"", "9:5: expected int, got string"),
        ("items[0].missing = 1", "9:5: unknown field missing on Item"),
    ] {
        rejects(&source(mutation), expected);
    }
}

#[test]
fn typed_state_assignment_with_await() {
    build(
        r#"import api
state n: int = 0
Button("Go") {
    n = n == 0 ? await api.fetch(1) : 1
}"#,
        Trust::App,
    )
    .unwrap();
}

#[test]
fn typed_state_checks_local_after_await() {
    rejects(
        r#"import api
state n: int = 0
Button("Go") {
    let text: string = str(await api.fetch(1))
    n = text
}"#,
        "5:5: expected int, got string",
    );
}

#[test]
fn awaited_mutation_keeps_record_context() {
    build(
        r#"type Item { count: int }
state items: [Item] = []
async func get() { return 2 }
Button("Go") { items = [["count": 1], ["count": await get()]] }"#,
        Trust::App,
    )
    .unwrap();
}

#[test]
fn an_awaited_right_operand_keeps_the_type_of_the_whole_expression() {
    let source = |statement: &str| {
        format!(
            r#"type Item {{ name: string }}
type Folder {{ label: string }}
state cached: Item? = nil
state folder: Folder? = nil
state nick: string? = nil
state retries: int = 0
state ready: bool = true
state title: string = ""
func caption(text: string) -> string = "[" + text + "]"
func make(name: string) -> Item = ["name": name]
func show(item: Item) {{ title = item.name }}
async func load(value) {{ return value }}
on go() {{ {statement} }}
Text(title)"#
        )
    };
    for (statement, expected) in [
        (
            "show(cached ?? await load([\"name\": \"Loaded\"]))",
            "Loaded",
        ),
        ("show(cached ?? make(await load(\"Loaded\")))", "Loaded"),
        (
            "title = caption(nick ?? await load(nil) ?? await load(\"Loaded\"))",
            "[Loaded]",
        ),
        (
            "title = caption(retries || await load(\"Loaded\"))",
            "[Loaded]",
        ),
        (
            "title = caption(ready && await load(\"Loaded\"))",
            "[Loaded]",
        ),
        (
            "title = (folder ?? await load(make(\"Loaded\"))).name",
            "Loaded",
        ),
    ] {
        shows(&source(statement), expected);
    }
    assert_eq!(
        build(
            &source("title = caption(cached ?? make(await load(\"Loaded\")))"),
            Trust::App
        )
        .unwrap_err()
        .to_string(),
        "13:19: expected string, got Item"
    );
}

#[test]
fn awaited_mutation_uses_bound_state_type() {
    let source = |value: &str| {
        format!(
            r#"import api
state value: int = 0
state text: string = ""
component Editor(value) {{
    Button("Go") {{
        await api.fetch(1)
        value = {value}
    }}
}}
Editor(value: $text)"#
        )
    };
    build(&source("\"good\""), Trust::App).unwrap();
    rejects(&source("2"), "7:9: expected string, got int");
}

#[test]
fn flat_await_sequence_honors_generated_action_budget() {
    let source = |count| {
        format!(
            "import api\non go() {{\n{}}}\nText(\"ok\")",
            "await api.fetch(1)\n".repeat(count)
        )
    };
    let limit = 4096;
    let doc = build(&source(limit), Trust::User).unwrap();
    let mut next = doc.handlers[0].action;
    let mut visited = HashSet::new();
    while next >= 0 {
        assert!(visited.insert(next));
        let [ActionOp::AwaitHost { site, .. }] = doc.actions[next as usize].ops.as_slice() else {
            panic!("expected one await per continuation")
        };
        next = site.resume;
    }
    assert_eq!(visited.len(), limit);
    assert_eq!(
        build(&source(limit + 1), Trust::User)
            .unwrap_err()
            .to_string(),
        "0:0: more than 4096 generated actions"
    );
}

#[test]
fn sequential_helpers_do_not_consume_nesting_depth() {
    let calls = "bump(1)\n".repeat(33);
    let source = format!(
        r#"state total = 0
func bump(amount) {{ total += amount }}
on go() {{ {calls} }}
Text("ok")"#
    );
    run(&source, "go", |page| {
        assert_eq!(
            language::state(page, "total"),
            loom_compiler::Value::Int(33)
        )
    });
    rejects(
        r#"async func recurse() { await recurse() }
on go() { await recurse() }
Text("ok")"#,
        "1:24: action function recurse expands too deeply",
    );
}

#[test]
fn compile_errors_for_await_outside_actions() {
    for (source, expected) in [
        (
            r#"import api
Text(await api.fetch(1))"#,
            "2:6: await is only allowed inside actions",
        ),
        (
            r#"import api
Text("hi").opacity(await api.fetch(1))"#,
            "2:20: await is only allowed inside actions",
        ),
        (
            r#"import api
if await api.fetch(1) { Text("a") }"#,
            "2:4: await is only allowed inside actions",
        ),
        (
            r#"import api
for x in await api.fetch(1) { Text("\(x)") }"#,
            "2:10: await is only allowed inside actions",
        ),
        (
            r#"import api
VStack {
    let x = await api.fetch(1)
    Text("\(x)")
}"#,
            "3:13: await is only allowed inside actions",
        ),
        (
            r#"import api
state x = await api.fetch(1)
Text("\(x)")"#,
            "2:11: await is only allowed inside actions",
        ),
        (
            r#"import api
meta title = await api.fetch(1)
Text("hi")"#,
            "2:14: await is only allowed inside actions",
        ),
        (
            r#"import api
func bad() = await api.fetch(1)
Text("\(bad())")"#,
            "2:14: await is only allowed inside actions",
        ),
        (
            r#"import api
func bad() { return await api.fetch(1) }
Text("\(bad())")"#,
            "3:9: bad is an action function; call it inside an action",
        ),
        (
            r#"import api
state xs = [1, 2]
Button("Go") {
    let ys = map(xs, x => await api.fetch(x))
    xs = ys
}"#,
            "4:22: await is not allowed inside a lambda",
        ),
    ] {
        rejects(source, expected);
    }
}

#[test]
fn compile_errors_for_misuse_of_async_functions_and_modifiers() {
    for (source, trust, expected) in [
        (
            r#"import api
Button("Go") {
    await api.ping()
}"#,
            Trust::App,
            "3:5: api.ping is not async; remove `await`",
        ),
        (
            r#"import api
Button("Go") {
    await api.calc(1)
}"#,
            Trust::App,
            "3:5: api.calc is not async; remove `await`",
        ),
        (
            r#"import api
Button("Go") {
    api.fetch(1)
}"#,
            Trust::App,
            "3:5: api.fetch is async; call it with `await`",
        ),
        (
            r#"import api
Text("\(api.fetch(1))")"#,
            Trust::App,
            "2:9: api.fetch is async; call it with `await` inside an action",
        ),
        (
            r#"import api
Button("Go") {
    await api.fetch(1, 2)
}"#,
            Trust::App,
            "3:5: api.fetch(id) takes 1 arguments",
        ),
        (
            r#"import api
Button("Go") {
    await api.secret()
}"#,
            Trust::User,
            "3:5: api.secret needs app access; this document is user",
        ),
        (
            r#"Button("Go") {
    await api.fetch(1)
}"#,
            Trust::App,
            "2:5: add `import api` to use api.fetch",
        ),
        (
            r#"import api
async func f() { await api.fetch(1) }
Text("\(f())")"#,
            Trust::App,
            "3:9: f is async; call it with `await` inside an action",
        ),
        (
            r#"import api
async func f() { await api.fetch(1) }
Button("Go") { f() }"#,
            Trust::App,
            "3:16: f is async; call it with `await`",
        ),
        (
            r#"import api
async func f() { await api.fetch(1) }
Button("Go") { await(timeout: 5) f() }"#,
            Trust::App,
            "3:16: timeout: applies to library async functions",
        ),
        (
            r#"import api
Button("Go") {
    let x = await api.fetch(1)
    x = 2
}"#,
            Trust::App,
            "4:5: x is a let; declare it with var to change it",
        ),
        (
            r#"import api
Button("Go") {
    return 1
}"#,
            Trust::App,
            "3:5: only functions can return a value",
        ),
        (
            r#"import api
state e = true
Button("Go", exclusive: e) {
    await api.fetch(1)
}"#,
            Trust::App,
            "3:14: exclusive: must be a constant Bool",
        ),
        (
            r#"import api
async func loop() {
    await loop()
}
Button("Go") { await loop() }"#,
            Trust::App,
            "3:5: action function loop expands too deeply",
        ),
    ] {
        assert_eq!(
            build(source, trust).unwrap_err().to_string(),
            expected,
            "{source}"
        );
    }
}

#[test]
fn arguments_before_an_await_are_checked_like_other_arguments() {
    let source = |call: &str| {
        format!(
            r#"type Item {{ name: string }}
enum Tab {{ all, unread }}
state ready: bool = false
state title: string = ""
func add(item: Item, note: string) {{ title = item.name + note }}
func pick(tab: Tab, note: string) {{ title = tab + note }}
func list(tabs: [Tab], note: string) {{ title = join(tabs, ",") + note }}
func label(item: Item, note: string) -> string = item.name + note
async func load() {{ return "!" }}
on go() {{ {call} }}
Text(title)"#
        )
    };
    for (call, expected) in [
        ("add([\"name\": \"Ada\"], await load())", "Ada!"),
        ("title = label([\"name\": \"Ada\"], await load())", "Ada!"),
        ("pick(ready ? .all : .unread, await load())", "unread!"),
        ("list([.all, .unread], await load())", "all,unread!"),
    ] {
        shows(&source(call), expected);
    }
    for (call, message) in [
        (
            "add([\"nme\": \"Ada\"], await load())",
            "10:11: unknown field nme on Item",
        ),
        (
            "add([\"name\": 5], await load())",
            "10:11: expected string, got int",
        ),
        (
            "pick(ready ? .all : .unred, await load())",
            "10:11: unknown case unred on Tab",
        ),
    ] {
        assert_eq!(
            build(&source(call), Trust::App).unwrap_err().to_string(),
            message
        );
    }
}
