#![forbid(unsafe_code)]

use loom_compiler::{
    CompileError, ModuleSource, Options, Prelude, Trust, compile, compile_with_performance_checks,
    libraries::{Libraries, Library},
};

fn options(libraries: &Libraries) -> Options<'_> {
    Options { trust: Trust::App, prelude: None, libraries, resolver: None, source_id: None, lints: true, pixels: false }
}

const DECLARATIONS: &str = r#"state rows = []
state selected = ""
state strength = 4
component Badge(title) { Text(title).glass(radius: 9) }
component Tile(row, lit = false) { VStack { Text(row.name) }.glass(radius: row.radius, tint: lit ? "accent" : "card") }"#;

fn list(row: &str) -> String {
    format!("ScrollView {{ List {{ for row in rows key row.id {{\n{row}\n}} }} }}")
}

#[test]
fn costly_row_effects_report_the_compiled_site() {
    let libraries = Libraries::standard();
    let options = options(&libraries);
    for (row, expected) in [
        ("Text(row.name).glass(radius: 12)", Some("glass in every row")),
        ("Tile(row)", Some("glass in every row")),
        ("HStack { Text(row.name); Badge(title: row.time) }", Some("glass in every row")),
        ("Text(row.name).backdrop(blur: 20)", Some("a backdrop in every row")),
        ("Text(row.name).backdrop(tint: row.dark ? \"black\" : row.tint, blur: 20)", Some("a backdrop in every row")),
        ("Text(row.name).glass(radius: row.big ? 20 : 9, tint: row.tint)", Some("glass in every row")),
        ("Text(row.name).glass(radius: row.size / 2, tint: row.tint)", Some("glass in every row")),
        ("Image(row.image).blur(6)", Some("blur in every row")),
        ("Text(row.name).shadow(radius: 4, path: false)", Some("shadow(path: false) in every row")),
        ("Text(row.name).colorEffect(\"shimmer\", \"white\", animated: true)", Some("an animated shader in every row")),
        ("Text(row.name).colorEffect(\"tint\", row.tint, animated: true)", Some("an animated shader in every row")),
        ("Text(row.name).glass(radius: 12, tint: map(row.tags, t => t)[0])", Some("glass in every row")),
        ("if row.id == selected { Text(row.name).glass() } else { Text(row.name) }", None),
        ("ZStack { if row.id == selected { Rect().backdrop(blur: 20) }; Text(row.name) }", None),
        ("Text(row.name).glass().opacity(row.id == selected ? 1 : 0)", None),
        ("ZStack { Rect().glass() }.hidden(row.id != selected)", None),
        ("Image(row.image).blur(row.locked ? 6 : 0)", None),
        ("Text(row.name).backdrop(blur: row.id == selected ? 20 : 0)", None),
        ("Text(row.name).colorEffect(\"shimmer\", \"white\", animated: row.id == selected)", None),
        ("Text(row.name).sticky(row.header).glass()", None),
        ("HStack { Text(row.name); for tag in row.tags { Text(tag).glass() } }", None),
        ("Text(row.name).backdrop(blur: 20 * row.strength, tint: row.tint)", None),
        ("Text(row.name).backdrop(tint: row.tint, blur: row.id == selected ? 0 : 20)", None),
        ("Text(row.name).glass(radius: row.radius, look: row.look)", None),
        ("Text(row.name).colorEffect(\"shimmer\", row.tint, animated: row.live && true)", None),
        ("Text(row.name).background(.card).cornerRadius(12).shadow(6)", None),
        ("Text(row.name).shadow(color: \"black\", radius: 3, y: 1, opacity: 0.08)", None),
        ("Text(row.name).glass(radius: 9, look: \"baked\")", None),
        ("Text(row.name).glass(radius: row.radius, look: \"baked\")", None),
        ("Text(row.name).backdrop(material: \"menu\", tint: row.tint)", None),
        ("Text(row.name).backdrop(material: row.material, blur: 20)", None),
        ("Text(row.name).backdrop(material: \"variableBlur\", blur: 1, fade: \"bottom\")", None),
        ("Text(row.name).colorEffect(\"tint\", \"accent\", 0.5)", None),
        ("Image(row.image).layerEffect(\"identity\", passes: [[\"blur\": 6]])", None),
        ("Text(row.name).blur(0).gradient(colors: [\"accent\", \"purple\"])", None),
    ] {
        let source = format!("{DECLARATIONS}\n{}", list(row));
        for run in [compile, compile_with_performance_checks] {
            let result = run(&source, &options).unwrap();
            let found: Vec<_> =
                result.warnings.iter().filter(|w| w.message.contains("in every row of a List")).collect();
            if let Some(expected) = expected {
                assert_eq!(found.len(), 1, "{row}");
                assert!(found[0].message.starts_with(expected), "{row}");
                assert!(found[0].file.is_none() && !found[0].strict);
            } else {
                assert!(found.is_empty(), "{row}");
            }
        }
    }
}

#[test]
fn effects_are_counted_once_per_unbounded_row_site() {
    let libraries = Libraries::standard();
    let sites = |view: &str| {
        compile(&format!("{DECLARATIONS}\n{view}"), &options(&libraries))
            .unwrap()
            .warnings
            .into_iter()
            .filter(|w| w.message.contains("in every row of a List"))
            .map(|w| (w.line, w.column))
            .collect::<Vec<_>>()
    };
    assert_eq!(sites(&list("Text(row.name)\nHStack { Text(row.name).glass() }")), [(8, 10)]);
    for view in [
        "ScrollView(.horizontal) { HList { for row in rows { Text(row.name).glass() } } }",
        "ScrollView { LazyGrid(columns: 3) { for row in rows { Text(row.name).glass() } } }",
        "ScrollView { List { if selected != \"\" { for row in rows { Text(row.name).glass() } } } }",
        "ScrollView { List { for group in rows { Text(group.name); for row in group.rows { Text(row.name).glass() } } } }",
        "component Rows(items) { for row in items { Text(row.name).glass() } }\nScrollView { List { Rows(rows); Rows(rows) } }",
    ] {
        assert_eq!(sites(view).len(), 1, "{view}");
    }
    for view in [
        "ScrollView { List { for name in [\"Copy\", \"Pin\", \"Delete\"] { Text(name).glass() } } }",
        "ScrollView { List { for name in [\"Copy\", \"Pin\"] { Text(name).glass() }; for row in rows { Text(row.name) } } }",
        "ScrollView { List { for row in slice(rows, 0, 5) { Text(row.name).glass() } } }",
        "let tabs = [\"All\", \"Missed\"]\nScrollView { List { for tab in tabs { Text(tab).glass() } } }",
        "ScrollView { List { Text(\"Search\").glass(); for row in rows { Text(row.name) } } }",
        "ScrollView { List { for row in rows { Text(row.name) } } }.glass()",
        "ZStack { ScrollView { List { for row in rows { Text(row.name) } } }; Text(\"Edit\").glass() }",
    ] {
        assert!(sites(view).is_empty(), "{view}");
    }
}

#[test]
fn effects_point_to_the_module_definition_or_the_prelude_call_site() {
    let libraries = Libraries::standard();
    let resolve = |_: &str, _: Option<&str>| {
        Ok(ModuleSource {
            id: "/modules/row.loom".into(),
            text: "component Row(name) {\n    Text(name).glass()\n}".into(),
        })
    };
    let source = r#"import "./row.loom"
state rows = []
ScrollView { List { for row in rows { Row(name: row.name) } } }"#;
    let warnings = compile(source, &Options { resolver: Some(&resolve), ..options(&libraries) }).unwrap().warnings;
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].file.as_deref(), Some("/modules/row.loom"));
    assert_eq!(warnings[0].line, 2);

    let prelude =
        Prelude::parse("component Panel(name) { Frosted(name: name) }\ncomponent Frosted(name) { Text(name).glass() }")
            .unwrap();
    let source = "state rows = []
ScrollView { List {
    for row in rows { VStack { Panel(name: row.name) } }
} }";
    let warnings = compile(source, &Options { prelude: Some(&prelude), ..options(&libraries) }).unwrap().warnings;
    assert_eq!(warnings.len(), 1);
    assert_eq!((warnings[0].line, warnings[0].column), (3, 32));
    assert!(warnings[0].message.starts_with("Panel has glass in every row of a List"));
    assert!(warnings[0].file.is_none());
}

#[test]
fn row_height_requires_a_request_with_a_value_and_a_measured_difference() {
    for result in ["string", "void", "nil", ""] {
        let return_type = if result == "" { String::new() } else { format!(r#","returnType":"{result}""#) };
        let library = format!(
            r#"{{"name":"sample","functions":[{{"name":"fetch","kind":"async","parameters":["id"]{return_type}}}]}}"#
        );
        let mut libraries = Libraries::standard();
        libraries.declare(Library::from_json(&library).unwrap());
        let options = options(&libraries);
        for (second, expected_height) in [(24, false), (25, false), (64, true)] {
            let source = format!(
                "import sample\nstate rows = [1, 2]\nstate result = nil\nScrollView {{\n  List(spacing: 0) {{\n    for row in rows key row {{\n      VStack {{ if result == nil {{ Rect().frame(height: 24).onAppear {{ result = await sample.fetch(row) }} }} else {{ Rect().frame(height: {second}) }} }}.glass(radius: 12)\n    }}\n  }}\n}}.frame(height: 200)"
            );
            let ordinary = compile(&source, &options).unwrap();
            let checked = compile_with_performance_checks(&source, &options).unwrap();
            assert_eq!(ordinary.document.encoded().unwrap(), checked.document.encoded().unwrap());
            assert!(!ordinary.warnings.iter().any(|w| w.message.starts_with("This list row changes height")));
            let found: Vec<_> =
                checked.warnings.iter().filter(|w| w.message.starts_with("This list row changes height")).collect();
            if expected_height && result == "string" {
                assert_eq!(found.len(), 1);
                assert_eq!(found[0].line, 6);
                assert!(found[0].message.contains("24.0 to 64.0"));
            } else {
                assert!(found.is_empty());
            }
            for warnings in [&ordinary.warnings, &checked.warnings] {
                let found: Vec<_> = warnings.iter().filter(|w| w.message.starts_with("glass in every row")).collect();
                assert_eq!(found.len(), 1);
                assert_eq!(found[0].line, 7);
            }
        }
    }
}

const LOADING: &str = "Rect().frame(height: 24).onAppear { result = await sample.fetch(row) }";
const LOADED: &str = "Rect().frame(height: 64)";
const HEIGHT_WARNING: &str = "This list row changes height";
const EAGER_WARNING: &str = "This for loop builds every row";
const LIST: &str = "List(spacing: 0)";

fn sample_libraries() -> Libraries {
    let mut libraries = Libraries::standard();
    let sample = r#"{"name":"sample","functions":[
        {"name":"fetch","kind":"async","parameters":["id"],"returnType":"string"},
        {"name":"cached","kind":"source","parameters":[],"returnType":"string"}
    ]}"#;
    libraries.declare(Library::from_json(sample).unwrap());
    libraries
}

fn row_document(body: &str, container: &str, initial: &str, modifier: &str) -> String {
    format!(
        "import sample
state rows = [1, 2]
state result = {initial}
ScrollView {{
    {container} {{
        for row in rows key row {{
            {body}
        }}{modifier}
    }}
}}.frame(height: 200)"
    )
}

fn document(body: &str) -> String {
    row_document(body, LIST, "nil", "")
}

fn conditional() -> String {
    format!("if result == nil {{ {LOADING} }} else {{ {LOADED} }}")
}

fn compare_checks(source: &str, ordinary_lints: bool) -> (Vec<CompileError>, Vec<CompileError>) {
    let libraries = sample_libraries();
    let ordinary = compile(source, &Options { lints: ordinary_lints, ..options(&libraries) }).unwrap();
    let checked = compile_with_performance_checks(source, &options(&libraries)).unwrap();
    assert_eq!(ordinary.document.encoded().unwrap(), checked.document.encoded().unwrap(), "{source}");
    (ordinary.warnings, checked.warnings)
}

fn height_warnings(source: &str) -> Vec<CompileError> {
    let (_, checked) = compare_checks(source, false);
    checked.into_iter().filter(|w| w.message.starts_with(HEIGHT_WARNING)).collect()
}

#[test]
fn checking_height_preserves_the_glass_warning_at_its_original_position() {
    let source = document(&format!("VStack {{ {} }}.glass(radius: 12)", conditional()));
    let (ordinary, checked) = compare_checks(&source, true);
    fn glass(warnings: &[CompileError]) -> Vec<(&str, u32, u32)> {
        warnings
            .iter()
            .filter(|w| w.message.starts_with("glass in every row"))
            .map(|w| (w.message.as_str(), w.line, w.column))
            .collect()
    }
    let original = glass(&ordinary);
    assert_eq!(original.len(), 1);
    assert_eq!(glass(&checked), original);
    assert_eq!(original[0].1, 7);
    assert!(!ordinary.iter().any(|w| w.message.starts_with(HEIGHT_WARNING)));
    assert_eq!(
        checked.iter().filter(|w| w.message.starts_with(HEIGHT_WARNING)).map(|w| w.line).collect::<Vec<_>>(),
        [6]
    );
}

#[test]
fn request_changing_height_warns_at_the_row() {
    let warnings = height_warnings(&document(&conditional()));
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].line, 6);
    assert!(!warnings[0].strict);
    assert!(warnings[0].message.contains("24.0 to 64.0"));
    assert!(warnings[0].message.contains("Reserve the same height"));
}

#[test]
fn checking_height_preserves_ordinary_warnings_in_order() {
    let source = document(&conditional()) + "\nVStack { for item in rows key item { Text(item) } }";
    let (ordinary, checked) = compare_checks(&source, true);
    assert_eq!(ordinary.iter().filter(|w| w.message.starts_with(EAGER_WARNING)).count(), 1);
    assert_eq!(
        ordinary.iter().map(|w| &w.message).collect::<Vec<_>>(),
        checked.iter().filter(|w| !w.message.starts_with(HEIGHT_WARNING)).map(|w| &w.message).collect::<Vec<_>>()
    );
    assert_eq!(checked.iter().filter(|w| w.message.starts_with(HEIGHT_WARNING)).count(), 1);
}

#[test]
fn reversed_conditions_and_appearance_requests_on_the_outer_view_warn() {
    for source in [
        document(&format!("if nil != result {{ {LOADED} }} else {{ {LOADING} }}")),
        document(&format!(
            "VStack {{ if result == nil {{ Rect().frame(height: 24) }} else {{ {LOADED} }} }}.onAppear {{ result = await sample.fetch(row) }}"
        )),
        row_document(&conditional(), "LazyVStack", "nil", ""),
    ] {
        assert_eq!(height_warnings(&source).len(), 1, "{source}");
    }
}

#[test]
fn per_row_replies_must_update_the_same_missing_entry() {
    let direct = "if result[row] == nil { Rect().frame(height: 24).onAppear { result[row] = await sample.fetch(row) } } else { Rect().frame(height: 64) }";
    let guarded = "VStack { if result[row] == nil { Rect().frame(height: 24) } else { Rect().frame(height: 64) } }.onAppear { if result[row] == nil { result[row] = await sample.fetch(row) } }";
    let bound = "if result[row.id] == nil { Rect().frame(height: 24).onAppear { let response = await sample.fetch(row.id); result[row.id] = response } } else { Rect().frame(height: 64) }";
    let record = |body: &str| row_document(body, LIST, "[:]", "");
    let records = record(bound)
        .replace("state rows = [1, 2]", r#"state rows = [["id": 1], ["id": 2]]"#)
        .replace("key row {", "key row.id {");
    for source in [record(direct), record(guarded), records] {
        assert_eq!(height_warnings(&source).len(), 1, "{source}");
    }
    for body in [
        format!("ZStack {{ {direct} }}.frame(height: 64)"),
        direct.replace("result[row] = await", "result[row + 1] = await"),
        direct.replace("result[row] = await", "result[row] = nil; result[row] = await"),
        direct.replace("await sample.fetch(row) }", "await sample.fetch(row); result[row] = nil }"),
        direct.replace("result[row] == nil", "row == nil"),
    ] {
        assert!(height_warnings(&record(&body)).is_empty(), "{body}");
    }
}

#[test]
fn only_provably_empty_collections_stay_quiet() {
    let source = document(&conditional());
    let over = |items: &str| source.replace("for row in rows key row", &format!("for row in {items} key row"));
    for items in ["[]", "[:]"] {
        assert!(height_warnings(&over(items)).is_empty(), "{items}");
    }
    assert_eq!(height_warnings(&source.replace("state rows = [1, 2]", "state rows = []")).len(), 1);
    for items in ["[1, 2]", "slice(rows, 0, 2)"] {
        let warnings = height_warnings(&over(items));
        assert_eq!(warnings.len(), 1, "{items}");
        assert_eq!(warnings[0].line, 7, "{items}");
        assert!(warnings[0].file.is_none(), "{items}");
    }
}

#[test]
fn a_row_height_hint_does_not_reserve_space() {
    let source = row_document(&conditional(), LIST, "nil", ".rowHeight(64)");
    assert_eq!(height_warnings(&source).len(), 1);
}

#[test]
fn reserved_and_uncertain_heights_stay_quiet() {
    let body = conditional();
    let source = document(&body);
    let cached = |body: &str| row_document(body, LIST, "nil from sample.cached()", "");
    for source in [
        document(&format!("ZStack {{ {body} }}.frame(height: 64)")),
        source.replace("height: 24", "height: 64"),
        source.replace("onAppear", "onTap"),
        source.replace("await sample.fetch(row)", "\"ready\""),
        cached(&body.replace(".onAppear { result = await sample.fetch(row) }", "")),
        cached(&body),
        source.replace(LOADED, "Image(\"host:photo\")"),
        source.replace(LOADED, "Rect().frame(height: row * 20)"),
        source.replace(LOADED, "Rect().frame(height: 64).transition(\"fade\")"),
        row_document(&body, "HList", "nil", ""),
        row_document(&body, "List(.horizontal)", "nil", ""),
        row_document(&body, "LazyGrid(columns: 2)", "nil", ""),
        row_document(&body, "VStack", "nil", ""),
        document(&format!("{body}\nRect().frame(height: 100)")),
        row_document(&body, LIST, "\"cached\"", ""),
        document("Image(\"host:photo\")"),
    ] {
        assert!(height_warnings(&source).is_empty(), "{source}");
    }
}

#[test]
fn a_component_loop_can_warn_for_both_eager_rows_and_height() {
    let source = format!(
        "import sample
state items = [1, 2]
state result = nil
component Rows(items) {{
    for row in items key row {{
        {}
    }}
}}
VStack {{
    Rows(items: items)
    ScrollView {{ List {{ Rows(items: items) }} }}.frame(height: 200)
}}",
        conditional()
    );
    let libraries = sample_libraries();
    let warnings = compile_with_performance_checks(&source, &options(&libraries)).unwrap().warnings;
    for prefix in [EAGER_WARNING, HEIGHT_WARNING] {
        assert_eq!(
            warnings.iter().filter(|w| w.message.starts_with(prefix)).map(|w| w.line).collect::<Vec<_>>(),
            [5],
            "{prefix}"
        );
    }
}
