#![forbid(unsafe_code)]

mod support;

use loom_compiler::{Record, Value, command::driver::Profile, json, screen_build::{Input, cache_inputs}, service};
use loom_runtime::{binary::DecodeProfile, document::decode, layout::tree::Kind, model::Trust, session::Session};
use std::{fs, path::Path};
use support::Folder;

fn module_source(source: &str) -> bool {
    let request = Value::Record(Record::from_pairs([
        ("operation".into(), "isModule".into()),
        ("source".into(), source.into()),
    ]));
    let bytes = service::request(json::encode(&request).unwrap().as_bytes(), &|_, _| None).unwrap();
    let newline = bytes.iter().position(|&b| b == b'\n').unwrap();
    let reply = json::read(&bytes[..newline], 1 << 20, 16, true).unwrap();
    reply.as_record().unwrap().get("result") == Some(&Value::Bool(true))
}

fn text(path: &Path) -> String {
    let bytes = fs::read(path).unwrap();
    let page = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), Trust::App).unwrap();
    let root = page.instances().iter().find(|instance| instance.parent.is_none()).unwrap();
    assert_eq!(root.kind, Kind::Text as u8);
    let props = root.properties.slice(page.properties()).unwrap();
    let text = props.iter().find(|p| p.key == 0).unwrap();
    page.values().text(text.value).unwrap()
}

#[test]
fn screen_build_checks_module_declarations_without_prelude() {
    let root = Folder::new();
    let prelude = root.join("prelude.loom");
    fs::write(&prelude, r#"component Badge { Text("New") }"#).unwrap();
    let profile = Profile::load(None, None, Some(&prelude), &[]).unwrap();
    let file = root.join("definition.loom");
    let compile = |source: &str| {
        fs::write(&file, source).unwrap();
        profile.compile_screen(&file, |_| Ok(()))
    };
    let module = "let answer = 42";
    assert!(module_source(module));
    assert!(compile(module).unwrap().binary.is_none());
    for (source, is_module, diagnostic) in [
        ("", false, "0:0: error: no views"),
        ("state answer = 42", false, "0:0: error: no views"),
        ("component {", false, "1:11: error: expected identifier"),
        ("let answer = 42\nlet answer = 43", true, "2:5: error: duplicate state answer"),
    ] {
        assert_eq!(module_source(source), is_module, "{source}");
        let failure = compile(source).unwrap_err();
        let file_name = file.to_string_lossy();
        let file_name = if cfg!(windows) { file_name.replace('\\', "/") } else { file_name.into_owned() };
        assert_eq!(failure, format!("{file_name}:{diagnostic}"), "{source}");
    }
}

#[test]
fn folder_build_rechecks_shared_input_after_change() {
    let root = Folder::new();
    let source = root.join("Loom");
    let imports = source.join("Shared");
    let output = root.join("Output");
    let cache = root.join("Cache");
    fs::create_dir_all(&imports).unwrap();
    let module = imports.join("title.loom");
    let set_module = |title: &str| {
        fs::write(&module, format!(r#"component Title {{ Text("{title}") }}"#)).unwrap();
    };
    set_module("First");
    for name in ["left", "right"] {
        fs::write(source.join(format!("{name}.loom")), format!("import {name} from \"./Shared/title.loom\"\n{name}.Title()")).unwrap();
    }
    let prelude = root.join("prelude.loom");
    fs::write(&prelude, "").unwrap();
    let profile = Profile::load(None, None, Some(&prelude), &[]).unwrap();
    let build = || {
        let result = profile.build_folder(&source, &output, &cache, "test", |_| Ok(()));
        assert!(result.errors.is_empty(), "{:?}", result.errors);
        result.compiled
    };
    let titles = || ["left", "right"].map(|name| text(&output.join(format!("{name}.loomb"))));
    assert_eq!(build(), ["left.loom", "right.loom"]);
    assert_eq!(titles(), ["First", "First"]);
    assert!(build().is_empty());
    set_module("Second");
    assert_eq!(build(), ["left.loom", "right.loom"]);
    assert_eq!(titles(), ["Second", "Second"]);
}

#[test]
fn cache_inputs_keep_distinct_bytes_and_conflicting_reads() {
    let root = Input::new("main.loom", Some("Spacer()"));
    let first = Input::new("Café.svg", Some("one"));
    let changed = Input::new(&first.path, Some("two"));
    let other = Input::new("Cafe\u{301}.svg", Some("one"));
    let expected = [root.clone(), first.clone(), other.clone(), changed.clone()];
    let recorded = cache_inputs(vec![root, first.clone(), first, other, changed.clone(), changed]);
    assert_eq!(recorded, expected);
    assert_eq!(recorded.iter().map(|i| i.path.as_bytes()).collect::<Vec<_>>(),
               expected.iter().map(|i| i.path.as_bytes()).collect::<Vec<_>>());
}

#[test]
fn folder_build_restores_missing_cache_files_with_escaped_names() {
    let root = Folder::new();
    let source = root.join("Loom");
    let output = root.join("Output");
    let cache = root.join("Cache");
    fs::create_dir_all(&source).unwrap();
    let name = "demo.100% #é";
    let entry = format!("{name}.loom");
    let binary = format!("{name}.loomb");
    fs::write(source.join(&entry), r#"Text("Current")"#).unwrap();
    let prelude = root.join("prelude.loom");
    fs::write(&prelude, "").unwrap();
    let profile = Profile::load(None, None, Some(&prelude), &[]).unwrap();
    let build = || {
        let result = profile.build_folder(&source, &output, &cache, "test", |_| Ok(()));
        assert!(result.errors.is_empty(), "{:?}", result.errors);
        result.compiled
    };
    assert_eq!(build(), [entry.clone()]);
    let expected = fs::read(output.join(&binary)).unwrap();
    for file in [binary.clone(), format!("{name}.inputs"), "identity".into()] {
        assert!(build().is_empty());
        assert_eq!(fs::read(output.join(&binary)).unwrap(), expected);
        fs::remove_file(cache.join(file)).unwrap();
        assert_eq!(build(), [entry.clone()]);
        assert_eq!(fs::read(cache.join(&binary)).unwrap(), expected);
    }
}
