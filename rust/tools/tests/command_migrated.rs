#![forbid(unsafe_code)]
mod support;

use loom_tools::{json, protocol::Fields};
use std::{fs, path::Path, process::{Command, Output}};

fn run(folder: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_loom-tools")).current_dir(folder)
        .env_remove("LOOM_DEVELOPER_CLI").args(args).output().unwrap()
}

fn text(output: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr))
}

fn checked(folder: &Path, target: &str, count: i64, nodes: i64) {
    let output = run(folder, &["check", target, "--json"]);
    assert!(output.status.success(), "{}", text(&output));
    let report = json::parse(std::str::from_utf8(&output.stdout).unwrap()).unwrap();
    assert_eq!(report.integer("checked"), Some(count));
    assert_eq!(report.integer("nodes"), Some(nodes));
}

#[test]
fn check_accepts_viewless_modules_and_checks_module_errors() {
    let folder = support::Folder::new();
    fs::write(folder.join("Screen.loom"), "import parts from \"./Parts.loom\"\nparts.Tile()").unwrap();
    fs::write(folder.join("Parts.loom"), r#"component Tile { Text("Shared component") }"#).unwrap();
    checked(&folder, folder.to_str().unwrap(), 2, 1);
    checked(&folder, "Parts.loom", 1, 0);
    fs::write(folder.join("Viewless.loom"), "state count = 0").unwrap();
    let no_view = run(&folder, &["check", "Viewless.loom"]);
    assert!(!no_view.status.success());
    assert!(text(&no_view).contains("no views"), "{}", text(&no_view));
    fs::write(folder.join("Parts.loom"), r#"import "./Missing.loom""#).unwrap();
    let broken = run(&folder, &["check", "Parts.loom"]);
    assert!(!broken.status.success());
    assert!(text(&broken).contains("Missing.loom"), "{}", text(&broken));
}

#[test]
fn check_prints_errors_before_many_warnings() {
    let folder = support::Folder::new();
    let warnings = [r#"    Text("\q")"#; 12].join("\n");
    fs::write(folder.join("a.loom"), format!("VStack {{\n{warnings}\n}}")).unwrap();
    fs::write(folder.join("b.loom"), "Text(missing)").unwrap();
    let result = run(&folder, &["check", "."]);
    assert!(!result.status.success());
    assert!(text(&result).contains("b.loom"), "{}", text(&result));
}

#[test]
fn screens_import_from_whole_enclosing_loom_folder() {
    let root = support::Folder::new();
    let home = |name| {
        let folder = root.join(name);
        let pages = folder.join("pages");
        fs::create_dir_all(&pages).unwrap();
        fs::write(folder.join("parts.loom"), r#"component Tile(text) { Text(text).id("tile") }"#).unwrap();
        fs::write(pages.join("home.test.loom"), r#"test "tile" { expect(element("tile").text == "Ready") }"#).unwrap();
        let screen = pages.join("home.loom");
        fs::write(&screen, "import parts from \"../parts.loom\"\nparts.Tile(text: \"Ready\")").unwrap();
        screen
    };
    let screen = home("Loom");
    let screen = screen.to_str().unwrap();
    let checked = run(&root, &["check", screen]);
    assert!(checked.status.success(), "{}", text(&checked));
    let tested = run(&root, &["test", screen, "--json"]);
    assert!(tested.status.success(), "{}", text(&tested));
    let report = json::parse(std::str::from_utf8(&tested.stdout).unwrap()).unwrap();
    assert_eq!(report.integer("passed"), Some(1), "{}", text(&tested));
    let tree = run(&root, &["tree", screen]);
    assert!(tree.status.success(), "{}", text(&tree));
    assert!(text(&tree).contains("#tile"), "{}", text(&tree));
    let outside = home("Screens");
    let outside = run(&root, &["check", outside.to_str().unwrap()]);
    assert!(!outside.status.success());
    assert!(text(&outside).contains("home.loom:1:8 ../parts.loom: module path leaves the source directory"), "{}", text(&outside));
}

#[test]
fn docs_options_before_topic_do_not_hide_it() {
    let folder = support::Folder::new();
    let path = folder.to_str().unwrap();
    let docs = |arguments: &[&str]| {
        let args: Vec<_> = std::iter::once("docs").chain(arguments.iter().copied()).collect();
        let output = run(&folder, &args);
        assert!(output.status.success(), "{}", text(&output));
        String::from_utf8(output.stdout).unwrap()
    };
    let topic = docs(&["Toggle", "--repo", path]);
    assert!(topic.contains("### Toggle"), "{topic}");
    assert_eq!(docs(&["--repo", path, "Toggle"]), topic);
    assert_eq!(docs(&["--out", path, "Toggle", "--repo", path]), topic);
    assert!(docs(&["--repo", path]).starts_with("topics: "));
}
