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
        "4099:1: more than 4096 generated actions"
    );
    for (body, line) in [
        ("    for x in [1] { n += x }\n", 1370),
        ("    if n > 0 { await api.fetch(1) }\n", 4100),
        ("    withAnimation(1) { await api.fetch(1) }\n", 2051),
    ] {
        let source = format!("import api\nstate n = 0\non go() {{\n{}}}\nText(str(n))", body.repeat(limit + 1));
        let error = build(&source, Trust::App).unwrap_err().to_string();
        assert_eq!(error.split(':').next(), Some(line.to_string().as_str()), "{body}: {error}");
        assert!(error.ends_with(": more than 4096 generated actions"), "{body}: {error}");
    }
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
fn a_declared_local_checks_the_value_it_waits_for() {
    let page = |local: &str| {
        format!(
            "type Entry {{ id: int }}\nstate n = 0\nasync func number() -> int {{ return 1 }}\nasync func text() -> string {{ return \"a\" }}\nasync func maybe() -> int? {{ return nil }}\nasync func loose() {{ return 1 }}\nButton(\"Go\") {{\n    {local}\n}}\nText(str(n))"
        )
    };
    for (local, expected) in [
        ("let v: int = await text()", "expected int, got string"),
        ("var v: int = await text()", "expected int, got string"),
        ("let v: int = await maybe()", "expected int, got int?"),
        ("let v: int = str(await number())", "expected int, got string"),
        ("let v: int = \"\\(await number())\"", "expected int, got string"),
        ("let v: int = n > 1 ? \"a\" : await number()", "expected int, got string"),
        ("let v: [int] = [str(await number())]", "expected int, got string"),
        ("let v: Entry = [id: str(await number())]", "expected int, got string"),
    ] {
        rejects(&page(local), &format!("8:5: {expected}"));
    }
    for local in [
        "let v: int = await number()",
        "let v: double = await number()",
        "let v: int? = await maybe()",
        "let v: int = await maybe() ?? 1",
        "let v: string = await loose()",
        "let v: string = str(await number())",
        "let v: Entry = [id: await number()]",
        "let v: [int] = [await number(), 2]",
        "let v: int = await number() + 1",
    ] {
        let source = page(local);
        assert_eq!(build(&source, Trust::App).err().map(|e| e.to_string()), None, "{source}");
    }
}

#[test]
fn a_loop_in_an_action_needs_a_list() {
    let source = |items: &str| {
        format!(
            "state count: int = 2\nstate later = 0\nstate name: string = \"xy\"\nstate marks: [int]? = nil\nstate out: string = \"-\"\nfunc items(x: int) -> [int] = [x]\non go() {{\n    later = [7]\n    var rows = 0\n    rows = [8]\n    for x in {items} {{ out = out + str(x) }}\n}}\nText(out)"
        )
    };
    for (items, expected) in [
        ("count", "11:14: for needs a list, got int"),
        ("count(name)", "11:14: for needs a list, got int"),
        ("count + 1", "11:14: for needs a list, got int"),
        ("5", "11:5: for needs a list, got int"),
        ("1.5", "11:5: for needs a list, got double"),
        ("true", "11:5: for needs a list, got bool"),
    ] {
        rejects(&source(items), expected);
    }
    for (items, expected) in [
        ("[1, 2]", "-12"),
        ("name", "-xy"),
        ("marks", "-"),
        ("later", "-7"),
        ("rows", "-8"),
        ("[rows][0]", "-8"),
        ("items(count)", "-2"),
        ("[\"a\": 1]", "-{key: a, value: 1}"),
    ] {
        shows(&source(items), expected);
    }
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

#[test]
fn local_action_notify_executes_alongside_unaliased_pure_notify_import() {
    use loom_compiler::{ModuleSource, Options, compile};
    use loom_runtime::{binary::DecodeProfile, document::decode};

    let libs = Libraries::standard();
    let module = "func notify(x: int) -> int = x + 1";
    let resolver = |path: &str, _: Option<&str>| match path {
        "./m.loom" => Ok(ModuleSource {
            id: path.to_owned(),
            text: module.to_owned(),
        }),
        other => Err(format!("missing {other}")),
    };
    let options = Options {
        trust: Trust::App,
        prelude: None,
        libraries: &libs,
        resolver: Some(&resolver),
        source_id: None,
        lints: false,
        pixels: false,
    };

    for source in [
        "import \"./m.loom\"\nstate count = 0\nfunc notify() { count += 1 }\non go() { notify() }\nText(\"\\(count):\\(notify(41))\")",
        "import \"./m.loom\"\nstate count = 0\nfunc notify() { count += 1 }\nfunc wrapper() { notify() }\non go() { wrapper() }\nText(\"\\(count):\\(notify(41))\")",
        "import \"./m.loom\"\nstate count = 0\nfunc notify() { count += 1 }\nfunc dispatch() {\n  let step = 1\n  notify()\n}\non go() { dispatch() }\nText(\"\\(count):\\(notify(41))\")",
    ] {
        let bytes = compile(source, &options).unwrap().document.encoded().unwrap();
        let doc = decode(&bytes, DecodeProfile::Bundled).unwrap();
        let mut session = Session::open(doc, model::Trust::App).unwrap();
        session.step(&[Event::Handler("go", &[])]).unwrap();
        assert_eq!(language::text(&session, 0), "1:42", "{source}");
    }
}

#[test]
fn async_timer_let_compound_event_param_and_unbound_param_parity() {
    for change in ["t = \"bad\"", "t += 1", "t.toggle()", "t.append(1)", "t[0] = 1", "t.f = 1"] {
        let source = format!(
            "import api\nstate t: int = 0\nButton(\"Go\") {{\n    await api.fetch(1)\n    let t = after(0.1) {{ emit(\"done\") }}\n    {change}\n}}"
        );
        rejects(&source, "6:5: t is a let; declare it with var to change it");
    }

    rejects(
        "import api\non run(x) {\n    await api.fetch(1)\n    x += 1\n}\nText(\"\")",
        "4:5: x is a let; declare it with var to change it",
    );
    rejects(
        "import api\non run(x) {\n    x += await api.fetch(1)\n}\nText(\"\")",
        "3:5: x is a let; declare it with var to change it",
    );

    for body in [
        "await api.fetch(1)\n        count = \"bad\"",
        "await api.fetch(1)\n        count += \"bad\"",
        "await api.fetch(1)\n        count.toggle()",
        "count = await api.fetch(1)",
    ] {
        let source = format!(
            "import api\nstate count: int = 0\ncomponent Row(count) {{\n    Button(\"Go\") {{\n        {body}\n    }}\n}}\nRow(count: 1)"
        );
        let error = build(&source, Trust::App).unwrap_err().to_string();
        assert!(
            error.contains("count was not given a $binding, so an action cannot change it; pass $slot"),
            "{body}: {error}"
        );
    }
}

#[test]
fn an_awaited_function_returns_its_declared_type() {
    for (function, expected) in [
        ("async func load() -> int {\n    n = 1\n    return \"x\"\n}", "4:5: expected int, got string"),
        ("func load() -> int {\n    n = 1\n    return \"x\"\n}", "4:5: expected int, got string"),
        (
            "async func load() -> int {\n    let text = \"x\"\n    if n > 1 {\n        return 1\n    }\n    return text\n}",
            "7:5: expected int, got string",
        ),
        (
            "type Entry { id: int }\nasync func load() -> Entry {\n    return [id: \"x\"]\n}",
            "4:5: expected int, got string",
        ),
    ] {
        rejects(&format!("state n = 0\n{function}\nButton(\"Go\") {{ let v = await load() }}\nText(str(n))"), expected);
    }
    for function in [
        "async func load() -> int { return 1 }",
        "async func load() -> double { return 1 }",
        "async func load() -> int? { return nil }",
        "async func load() { return \"x\" }",
        "async func next() -> int { return 1 }\nasync func load() -> int { return await next() }",
    ] {
        let source = format!("state n = 0\n{function}\nButton(\"Go\") {{ let v = await load() }}\nText(str(n))");
        assert_eq!(build(&source, Trust::App).err().map(|e| e.to_string()), None, "{source}");
    }
}

#[test]
fn awaited_result_types_are_checked_where_used() {
    let header = r#"type Entry { id: int }
state n: int = 0
state items: [int] = []
state entry: Entry = [id: 1]
async func number() -> int { return 1 }
async func text() -> string { return "a" }
async func maybe() -> int? { return nil }
async func make() -> Entry { return [id: 1] }
async func take(x: int) { n = x }
"#;
    for (body, expected) in [
        ("n = await text()", "11:5: expected int, got string"),
        ("n = await maybe()", "11:5: expected int, got int?"),
        ("items.append(await text())", "11:5: expected int, got string"),
        ("items[0] = await text()", "11:5: expected int, got string"),
        ("entry.id = await text()", "11:5: expected int, got string"),
        ("let v: int = n > 1 ? 1 : await text()", "11:5: expected int, got string"),
        ("let v: [int] = [await text()]", "11:5: expected int, got string"),
        ("let v: Entry = [id: await text()]", "11:5: expected int, got string"),
        ("let v = await text()\n    n = v", "12:5: expected int, got string"),
        ("let v = await make()\n    n = v.missing", "12:11: unknown field missing on Entry"),
        ("await take(await text())", "11:5: expected int, got string"),
    ] {
        let source = format!("{header}Button(\"Go\") {{\n    {body}\n}}\nText(str(n))");
        rejects(&source, expected);
    }
    let returning = format!("{header}async func load() -> int {{\n    return await text()\n}}\nButton(\"Go\") {{ let v = await load() }}\nText(str(n))");
    rejects(&returning, "11:5: expected int, got string");
    for body in [
        "n = await number()",
        "n = await maybe() ?? 1",
        "items.append(await number())",
        "entry.id = await number()",
        "let v = await number()\n    n = v",
        "let v = await make()\n    n = v.id",
        "await take(await number())",
    ] {
        let source = format!("{header}Button(\"Go\") {{\n    {body}\n}}\nText(str(n))");
        assert_eq!(build(&source, Trust::App).err().map(|e| e.to_string()), None, "{source}");
    }
}

#[test]
fn statements_after_a_return_are_checked() {
    for (body, expected) in [
        ("return\n    n = \"bad\"", "5:5: expected int, got string"),
        ("return\n    missing = 1", "5:5: unknown state missing"),
        ("return\n    api.ping(1)", "5:5: api.ping() takes 0 arguments"),
        ("if n > 0 {\n        return\n        n = \"bad\"\n    }", "6:9: expected int, got string"),
        ("return\n    return\n    n = \"bad\"", "6:5: expected int, got string"),
    ] {
        rejects(&format!("import api\nstate n: int = 0\non go() {{\n    {body}\n}}\nText(str(n))"), expected);
    }
    rejects(
        "state n: int = 0\nasync func load() -> int { return 1 }\nasync func twice() -> int {\n    return await load()\n    n = \"bad\"\n}\nButton(\"Go\") { n = await twice() }\nText(str(n))",
        "5:5: expected int, got string",
    );
    run("state n: int = 0\non go() {\n    n = 1\n    return\n    n = 2\n}\nText(str(n))", "go", |page| {
        assert_eq!(language::state(page, "n"), loom_compiler::Value::Int(1));
    });
    let source = |tail: &str| format!("state n: int = 0\non go() {{\n    n = 1\n    return\n{tail}}}\nText(str(n))");
    let compiled = |tail: &str| build(&source(tail), Trust::App).unwrap().encoded().unwrap();
    assert_eq!(compiled("    n = 2\n    if n > 1 { n = 3 }\n"), compiled(""));
}

#[test]
fn timer_inside_a_function_cannot_return_a_value() {
    for source in [
        "state n: int = 0\nasync func load() -> int {\n    after(0.1) {\n        return 42\n    }\n    return 1\n}\nButton(\"Go\") { n = await load() }\nText(str(n))",
        "state n: int = 0\nasync func load() -> int {\n    after(0.1) {\n        return \"wrong\"\n    }\n    return 1\n}\nButton(\"Go\") { n = await load() }\nText(str(n))",
        "state n: int = 0\nasync func load() -> int {\n    every(0.1) {\n        if n == 0 {\n            return 42\n        }\n    }\n    return 1\n}\nButton(\"Go\") { n = await load() }\nText(str(n))",
        "state n: int = 0\nfunc run() {\n    after(0.1) {\n        return 1\n    }\n}\nButton(\"Go\") { run() }\nText(str(n))",
    ] {
        let err = build(source, Trust::App).err().map(|e| e.to_string());
        assert!(
            err.as_deref().is_some_and(|m| m.ends_with("only functions can return a value")),
            "expected 'only functions can return a value' for:\n{source}\ngot: {err:?}"
        );
    }
    for source in [
        "state n: int = 0\nasync func load() -> int {\n    after(0.1) {\n        n = 1\n        return\n    }\n    return 2\n}\nButton(\"Go\") { n = await load() }\nText(str(n))",
        "state n: int = 0\nfunc helper() -> int {\n    n = 2\n    return 42\n}\nasync func load() -> int {\n    after(0.1) {\n        helper()\n    }\n    return 1\n}\nButton(\"Go\") { n = await load() }\nText(str(n))",
        "state n: int = 0\nfunc helper() -> int {\n    n = 2\n    return 42\n}\nButton(\"Go\") {\n    after(0.1) {\n        helper()\n    }\n}\nText(str(n))",
    ] {
        assert_eq!(build(source, Trust::App).err().map(|e| e.to_string()), None, "{source}");
    }
}
