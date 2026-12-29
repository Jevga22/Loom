#![forbid(unsafe_code)]

use loom_compiler::{CompileError, ModuleSource, Options, Prelude, Trust, compile, libraries::Libraries};

struct Module<'a> {
    path: &'a str,
    id: &'a str,
    text: &'a str,
}

fn warnings(source: &str, modules: &[Module<'_>], prelude: Option<&Prelude>) -> Vec<CompileError> {
    let resolve = |path: &str, _: Option<&str>| {
        let module = modules.iter().find(|entry| entry.path == path).unwrap();
        Ok(ModuleSource { id: module.id.to_string(), text: module.text.to_string() })
    };
    let options = Options {
        trust: Trust::App,
        prelude,
        libraries: &Libraries::standard(),
        resolver: if modules.is_empty() { None } else { Some(&resolve) },
        source_id: None,
        lints: true,
        pixels: false,
    };
    compile(source, &options).unwrap().warnings
}

fn dropped(source: &str, modules: &[Module<'_>]) -> Vec<CompileError> {
    warnings(source, modules, None).into_iter().filter(|w| w.message.contains("dropped")).collect()
}

#[test]
fn conditional_modifiers_warn_at_the_call_site() {
    let found = dropped(
        r##"state on = true
component Badge(on) {
    if on {
        Rect().frame(width: 4, height: 4)
    } else {
        Circle().frame(width: 4, height: 4)
    }
}
VStack {
    Badge(on: on).offset(x: 3, y: 4).frame(width: 10, height: 10).color("#ff0000ff")
}"##,
        &[],
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].line, 10);
    assert_eq!(found[0].file, None);
    let message = &found[0].message;
    assert!(message.starts_with(".offset, .frame on Badge are dropped"), "{message}");
    assert!(!message.contains(".color"), "{message}");
}

#[test]
fn loop_modifiers_warn() {
    let found = dropped(
        r#"state items = [1, 2]
component Dots(items) {
    for i in items {
        Circle().frame(width: 4, height: 4)
    }
}
HStack {
    Dots(items: items).padding(4)
}"#,
        &[],
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].message.contains("a for loop"), "{found:?}");
}

#[test]
fn module_hits_name_the_module() {
    let module = r#"component Inner(on) {
    if on {
        Rect().frame(width: 4, height: 4)
    }
}

component Outer(on) {
    ZStack {
        Inner(on: on).offset(x: 2, y: 2).id("inner")
    }
}"#;
    let found = dropped(
        r#"import "./parts.loom"
state on = true
VStack {
    Outer(on: on)
}"#,
        &[Module { path: "./parts.loom", id: "/modules/parts.loom", text: module }],
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].file.as_deref(), Some("/modules/parts.loom"));
    assert_eq!(found[0].line, 9);
    assert!(found[0].message.starts_with(".offset, .id on Inner are dropped"), "{found:?}");
}

#[test]
fn shared_parts_warn_once() {
    let prelude = Prelude::parse(
        r#"component Badge(on) { if on { Rect() } else { Circle() } }
component Tile(on) {
    ZStack { Badge(on: on).margin(4) }
}
//@family chat
component Dot(on) {
    ZStack { Badge(on: on).id("dot"); Rect().frame(width: 6, height: 6).padding(3) }
}"#,
    )
    .unwrap();
    let found = warnings(
        r#"state on = true
VStack { Tile(on: on); Tile(on: on); Dot(on: on); Dot(on: !on) }"#,
        &[],
        Some(&prelude),
    );
    let mut sites: Vec<_> =
        found.iter().map(|w| (w.file.as_deref(), w.line, w.message.chars().take(29).collect::<String>())).collect();
    sites.sort();
    assert_eq!(
        sites,
        [
            (Some("prelude"), 3, ".margin on Badge is dropped: ".to_owned()),
            (Some("prelude/chat"), 2, ".id on Badge is dropped: its ".to_owned()),
            (Some("prelude/chat"), 2, "padding after a fixed .frame(".to_owned())
        ]
    );
}

#[test]
fn padding_names_each_module() {
    let modules = ["A", "B"].map(|name| {
        (format!("./{name}.loom"), format!("component {name}() {{ Rect().frame(width: 6, height: 6).padding(3) }}"))
    });
    let modules = modules.each_ref().map(|(path, text)| Module { path, id: path, text });
    let found = warnings(
        r#"import "./A.loom"
import "./B.loom"
VStack { A(); B(); B() }"#,
        &modules,
        None,
    );
    let mut files: Vec<_> = found.iter().map(|w| w.file.as_deref()).collect();
    files.sort();
    assert_eq!(files, [Some("./A.loom"), Some("./B.loom")]);
}

#[test]
fn rendered_folded_and_honoured_modifiers_stay_quiet() {
    let found = dropped(
        r##"state on = true
component Boxed(on) {
    ZStack {
        if on {
            Rect().frame(width: 4, height: 4)
        }
    }
}
component Folded(wide) {
    if wide {
        Rect().frame(width: 8, height: 4)
    } else {
        Rect().frame(width: 4, height: 4)
    }
}
component Label(on) {
    if on {
        Text("a")
    } else {
        Text("b")
    }
}
component Leaving(on) {
    if on {
        Text("c")
    }
}
VStack {
    Boxed(on: on).offset(x: 3, y: 4).frame(width: 10, height: 10)
    Folded(wide: true).offset(x: 3, y: 4).id("folded")
    Label(on: on).font(size: 13, weight: "medium").color("#ff0000ff").hidden(!on)
    Leaving(on: on).transition("|fade").animation(duration: 0.2, curve: "easeOut")
}"##,
        &[],
    );
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn appear_transition_warns() {
    let found = dropped(
        r#"state on = true
component Leaving(on) {
    if on {
        Text("c")
    }
}
VStack {
    Leaving(on: on).transition("fade|fade").animation(duration: 0.2, curve: "easeOut")
}"#,
        &[],
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].message.starts_with(".transition on Leaving is dropped (.transition keeps only its exit side)"),
        "{found:?}"
    );
}

#[test]
fn group_root_is_named() {
    let found = dropped(
        r#"component Pair() { Group { Text("a"); Text("b") } }
VStack { Pair().padding(4) }"#,
        &[],
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].message.contains("its body is a Group,"), "{found:?}");
}
