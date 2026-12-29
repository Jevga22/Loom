#![forbid(unsafe_code)]

#[path = "../../tools/tests/support/mod.rs"]
mod support;

use loom_tools::{Value, json, protocol::Fields};
use std::{fs, path::Path, process::Command};
use support::Folder;

fn check(screen: &str, args: &[&str], passed: i64) {
    let dir = Folder::new();
    let files = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/async_clock")
        .join(screen);
    for file in fs::read_dir(files).unwrap() {
        let file = file.unwrap();
        fs::copy(file.path(), dir.join(file.file_name())).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_loomc"))
        .current_dir(&*dir)
        .arg("test")
        .arg(format!("{screen}.loom"))
        .args(args)
        .arg("--json")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let report = json::parse(std::str::from_utf8(&output.stdout).unwrap()).unwrap();
    assert_eq!(report.field("ok"), &Value::Bool(true));
    assert_eq!(report.field("passed"), &Value::Int(passed));
    assert_eq!(report.field("failed"), &Value::Int(0));
}

#[test]
fn async_mocks_route_each_sequence_entry_to_reply_or_catch() {
    check("status", &["--library", "api.json"], 3);
}

#[test]
fn async_twin_of_an_action_takes_the_scenario_mock() {
    check("picker", &["--library", "api.json"], 2);
}

#[test]
fn awaited_sleep_runs_on_the_test_clock() {
    check("toast", &[], 1);
}

#[test]
fn await_timeout_runs_on_the_test_clock() {
    check("load", &[], 2);
}
