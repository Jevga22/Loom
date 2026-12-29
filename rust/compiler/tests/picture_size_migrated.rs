#![forbid(unsafe_code)]

use loom_compiler::{ModuleSource, Options, Prelude, Trust, compile_with_performance_checks, libraries::Libraries};

#[test]
fn picture_warning_names_module_file_and_line() {
    let libraries = Libraries::standard();
    let resolver = |_: &str, _: Option<&str>| {
        Ok(ModuleSource {
            id: "/modules/card.loom".into(),
            text: "component Card(photo) {\n    Image(photo)\n}".into(),
        })
    };
    let options = Options {
        trust: Trust::App,
        prelude: None,
        libraries: &libraries,
        resolver: Some(&resolver),
        source_id: None,
        lints: true,
        pixels: false,
    };
    let source = r#"import "./card.loom"
state photo = "photo:1"
VStack { Card(photo: photo) }"#;
    let found = compile_with_performance_checks(source, &options).unwrap();
    let matched: Vec<_> = found.warnings.iter().filter(|w| w.message.contains("or a placeholder:")).collect();
    assert_eq!(matched.iter().map(|w| w.file.as_deref()).collect::<Vec<_>>(), [Some("/modules/card.loom")]);
    assert_eq!(matched.iter().map(|w| w.line).collect::<Vec<_>>(), [2]);
}

#[test]
fn picture_warning_reports_prelude_component_at_callsite() {
    let libraries = Libraries::standard();
    let prelude = Prelude::parse("component Picture(name) { Image(name) }").unwrap();
    let options = Options {
        trust: Trust::App,
        prelude: Some(&prelude),
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: true,
        pixels: false,
    };
    let source = r#"state photo = "photo:1"
VStack {
    Picture(name: photo)
}"#;
    let found = compile_with_performance_checks(source, &options).unwrap();
    let matched: Vec<_> = found.warnings.iter().filter(|w| w.message.contains("or a placeholder:")).collect();
    assert_eq!(matched.iter().map(|w| w.line).collect::<Vec<_>>(), [3]);
    assert_eq!(matched.iter().map(|w| w.column).collect::<Vec<_>>(), [5]);
    assert!(matched[0].message.starts_with("Picture has a picture without a size or a placeholder"));
    assert!(matched[0].file.is_none());
}

#[test]
fn two_warnings_at_one_prelude_call_keep_distinct_messages() {
    let libraries = Libraries::standard();
    let prelude = Prelude::parse(r#"component Tile(name) { Image(name).contentMode("fill").glass() }"#).unwrap();
    let options = Options {
        trust: Trust::App,
        prelude: Some(&prelude),
        libraries: &libraries,
        resolver: None,
        source_id: None,
        lints: true,
        pixels: false,
    };
    let source = r#"state rows = []
ScrollView { List {
    for row in rows { Tile(name: row.photo) }
} }"#;
    let found = compile_with_performance_checks(source, &options).unwrap();
    let tile: Vec<_> = found.warnings.iter().filter(|w| w.message.starts_with("Tile has ")).collect();
    assert_eq!(tile.iter().map(|w| w.line).collect::<Vec<_>>(), [3, 3]);
    assert!(tile.iter().any(|w| w.message.contains("glass in every row")));
    assert!(tile.iter().any(|w| w.message.contains("without a size or a placeholder")));
}
