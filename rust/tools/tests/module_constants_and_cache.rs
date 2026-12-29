#![forbid(unsafe_code)]

use loom_compiler::{Compiled, CompileError, ModuleSource, Options, Resolver, SourceMap, Trust, compile, compile_with_source_map, libraries::Libraries};
use loom_runtime::{binary::DecodeProfile, document::decode, layout::tree::Kind, model::Trust as RuntimeTrust, session::Session};
use std::cell::RefCell;

fn options<'a>(libraries: &'a Libraries, resolver: Option<Resolver<'a>>) -> Options<'a> {
    Options { trust: Trust::App, prelude: None, libraries, resolver, source_id: None, lints: true, pixels: false }
}

fn compiled(source: &str, resolver: Option<Resolver<'_>>) -> Result<Compiled, CompileError> {
    let libraries = Libraries::standard();
    compile(source, &options(&libraries, resolver))
}

fn mapped(source: &str, resolver: Option<Resolver<'_>>) -> (Compiled, SourceMap) {
    let libraries = Libraries::standard();
    compile_with_source_map(source, &options(&libraries, resolver), None, false).unwrap()
}

fn texts(doc: &Compiled) -> Vec<String> {
    let bytes = doc.document.encoded().unwrap();
    let page = Session::open(decode(&bytes, DecodeProfile::Bundled).unwrap(), RuntimeTrust::App).unwrap();
    page.instances().iter().filter(|instance| instance.kind == Kind::Text as u8).map(|instance| {
        let properties = instance.properties.slice(page.properties()).unwrap();
        let text = properties.iter().find(|p| p.key == 0).unwrap();
        page.values().text(text.value).unwrap()
    }).collect()
}

fn module(view: &str, module: &str) -> Result<Compiled, CompileError> {
    let resolver = |path: &str, _: Option<&str>| Ok(ModuleSource { id: path.into(), text: module.into() });
    compiled(&format!("import \"./values.loom\"\n{view}"), Some(&resolver))
}

#[test]
fn functions_and_module_constants_use_each_other() {
    for (definition, expected) in [
        (r#"let base = 4 + 1
let size = base * 2
export func area(n) = n * size + base"#, "35"),
        (r#"let base = 4 + 1
let size = double(base)
func double(n) = n * 2
export func area(n) = n * size + base"#, "35"),
        (r#"let sizes = map([1, 2], n => double(n))
func double(n) = n * 2 + extra
let extra = 1 + 1
export func area(n) = n * sum(sizes)"#, "30"),
    ] {
        assert_eq!(texts(&module("Text(str(area(3)))", definition).unwrap()), [expected]);
    }
}

#[test]
fn module_constant_calls_function_that_replaces_builtin() {
    let definition = r#"func unique(list) = "own " + str(count(list))
let size = unique([1, 1])
export func shown() = size"#;
    assert_eq!(texts(&module("Text(shown())", definition).unwrap()), ["own 2"]);
}

#[test]
fn computed_constant_has_same_bytecode_as_literal_value() {
    let document = |size: &str| {
        let names = if size == "5" { r#"["a1", "a2"]"# } else { r#"map([1, 2], n => "a" + str(n))"# };
        let definition = format!(r#"let size = {size}
let names = {names}
export func area(n) = n > 3 ? join(names, " ") : n * size"#);
        module("VStack { Text(str(area(3))) Text(str(area(4))) }", &definition).unwrap().document.encoded().unwrap()
    };
    assert_eq!(document("2 + 3"), document("5"));
}

#[test]
fn function_error_precedes_constant_error() {
    let message = |definition: &str| module("Text(str(area(3)))", definition).err().unwrap().to_string();
    assert!(message("let size = nothing(1)\nfunc broken(n) = missing(n)\nexport func area(n) = n * size").contains("missing"));
    assert!(message("let size = nothing(1)\nexport func area(n) = n * 2").contains("nothing"));
    assert!(message("let size = other + 1\nlet other = size + 1\nexport func area(n) = n * 2").contains("cycle"));
    let copies = (0..70).map(|i| format!("let copy{i} = list")).collect::<Vec<_>>().join("\n");
    assert!(message(&format!("let list = range(100000)\n{copies}\nlet size = nothing(1)\nexport func area(n) = n * 2")).contains("nothing"));
}

#[test]
fn document_only_compilation_keeps_bytecode_and_imported_call_ranges() {
    let source = r#"import ui from "./parts.loom"
ui.Badge("👩🏽‍💻")"#;
    let resolve = |path: &str, _: Option<&str>| {
        assert_eq!(path, "./parts.loom");
        Ok(ModuleSource { id: path.into(), text: "component Badge(label) { Text(label).padding(4) }".into() })
    };
    let (a, map) = mapped(source, Some(&resolve));
    let b = compiled(source, Some(&resolve)).unwrap();
    assert_eq!(a.document.encoded().unwrap(), b.document.encoded().unwrap());
    let span = map.get(&a.document.root).unwrap();
    let utf16: Vec<_> = source.encode_utf16().collect();
    assert_eq!(String::from_utf16(&utf16[span.start as usize..span.end as usize]).unwrap(), r#"ui.Badge("👩🏽‍💻")"#);
}

#[test]
fn repeated_builtin_compile_preserves_aliases_and_source_ranges() {
    let source = r#"import axis from "loom:vec3"
import wind from "loom:wind"
Text(axis.dot([1, 2, 3], [4, 5, 6]))"#;
    let (first, first_map) = mapped(source, None);
    let renamed = source.replace("axis", "direction");
    let (second, second_map) = mapped(&renamed, None);
    let (repeated, repeated_map) = mapped(source, None);
    assert_eq!(first_map, repeated_map);
    assert_ne!(first_map, second_map);
    assert_eq!(first.document.encoded().unwrap(), repeated.document.encoded().unwrap());
    for doc in [&first, &second, &repeated] {
        assert_eq!(texts(doc), ["32"]);
    }
}

#[test]
fn concurrent_compiles_keep_independent_module_aliases() {
    let originals = [
        r#"import axis from "loom:vec3"
import wind from "loom:wind"
Text(axis.lerp(2, 8, 0.5))"#,
        r#"import flow from "loom:wind"
import basis from "loom:vec3"
Text(basis.lerp(2, 6, 0.5))"#,
    ];
    let expected = originals.map(|s| compiled(s, None).unwrap().document.encoded().unwrap());
    std::thread::scope(|scope| {
        let handles: Vec<_> = (0..16).map(|i| {
            let expected = &expected;
            scope.spawn(move || {
                let v = i % originals.len();
                assert_eq!(compiled(originals[v], None).unwrap().document.encoded().unwrap(), expected[v]);
            })
        }).collect();
        for handle in handles { handle.join().unwrap(); }
    });
}

#[test]
fn warm_builtin_still_checks_duplicate_imports() {
    compiled("import axis from \"loom:vec2\"\nText(0)", None).unwrap();
    let error = compiled(r#"import "loom:vec2"
import "loom:vec2"
Text(0)"#, None).err().unwrap();
    assert_eq!(error.line, 2);
    assert!(error.to_string().contains("duplicate imported declaration add"), "{error}");
}

#[test]
fn file_modules_keep_current_resolver_content() {
    let source = r#"import axis from "loom:vec2"
import local from "./caption.loom"
Text(local.caption())"#;
    for caption in ["Opening", "Changed"] {
        let requested = RefCell::new(Vec::new());
        let resolver = |path: &str, _: Option<&str>| {
            requested.borrow_mut().push(path.to_owned());
            Ok(ModuleSource { id: path.into(), text: format!("func caption() = \"{caption}\"") })
        };
        let doc = compiled(source, Some(&resolver)).unwrap();
        assert_eq!(*requested.borrow(), ["./caption.loom"]);
        assert_eq!(texts(&doc), [caption]);
    }
    let cycle = |path: &str, _: Option<&str>| Ok(ModuleSource { id: path.into(), text: "import \"./caption.loom\"".into() });
    let error = compiled(source, Some(&cycle)).err().unwrap();
    assert!(error.to_string().contains("module import cycle"), "{error}");
}
