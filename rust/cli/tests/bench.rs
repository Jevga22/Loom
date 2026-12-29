#![forbid(unsafe_code)]

use loom_tools::{Value, json, protocol::Fields};
use std::{
    env, fs,
    process::{self, Command},
    time::{SystemTime, UNIX_EPOCH},
};

#[test]
fn bench_falls_back_only_when_the_companion_is_absent() {
    let dir = env::temp_dir().join(format!(
        "loom-cli-bench-{}-{}",
        process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).unwrap();
    let executable = dir.join(format!("loomc{}", env::consts::EXE_SUFFIX));
    fs::copy(env!("CARGO_BIN_EXE_loomc"), &executable).unwrap();
    fs::write(dir.join("page.loom"), r#"Text("Hello")"#).unwrap();
    let bench = |args: &[&str]| {
        Command::new(&executable)
            .current_dir(&dir)
            .args(["bench", "page.loom", "--runs", "2"])
            .args(args)
            .output()
            .unwrap()
    };
    let saved = bench(&["--output", "report.json", "--json"]);
    let report = fs::read_to_string(dir.join("report.json"));
    let pictures = bench(&["--snapshots", "shots"]);
    let wrote_pictures = dir.join("shots").exists();
    let drive = Command::new(&executable)
        .current_dir(&dir)
        .args(["bench", "--drive", "--json"])
        .output()
        .unwrap();
    fs::create_dir(dir.join(format!("loomc-runtime{}", env::consts::EXE_SUFFIX))).unwrap();
    let broken = bench(&["--json"]);
    fs::remove_dir_all(dir).unwrap();

    assert!(saved.status.success(), "{saved:?}");
    assert!(saved.stderr.is_empty());
    let summary = json::parse(std::str::from_utf8(&saved.stdout).unwrap()).unwrap();
    assert_eq!(summary.field("ok"), &Value::Bool(true));
    assert_eq!(summary.integer("screens"), Some(1));
    let report = json::parse(&report.unwrap()).unwrap();
    assert_eq!(report.string("backend"), Some("rust"));
    assert_eq!(report.integer("runs"), Some(2));
    assert_eq!(
        report
            .field("screens")
            .field("page")
            .as_list()
            .unwrap()
            .len(),
        2
    );

    assert_eq!(pictures.status.code(), Some(1));
    assert!(pictures.stdout.is_empty());
    assert!(String::from_utf8_lossy(&pictures.stderr).contains("--snapshots"));
    assert!(!wrote_pictures);
    assert_eq!(drive.status.code(), Some(1));
    assert!(drive.stderr.starts_with(b"loomc-runtime:"));
    assert_eq!(broken.status.code(), Some(1));
    assert!(broken.stdout.is_empty());
    assert!(broken.stderr.starts_with(b"loomc-runtime:"));
}
