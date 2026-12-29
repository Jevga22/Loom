#![forbid(unsafe_code)]

#[path = "../../tools/tests/support/mod.rs"]
mod support;

use loom_tools::{Value, check::Environment, json, protocol::Fields};
use std::{fs, path::Path, process::Command};
use support::Folder;

const BAD: &str = "List { Text(\"message\").blur(8).shadow(radius: 4) }\n";
const GOOD: &str = "VStack { Text(\"message\").blur(8); List { Text(\"message\") } }\n";

fn check(path: &Path) -> Value {
    let report = Environment::default().check(path).unwrap();
    assert!(report.ok(), "{}", report.text(false, false));
    let reply = json::parse(&report.host_report(false, false)).unwrap();
    assert_eq!(reply.field("report").field("ok"), &Value::Bool(true));
    reply
}

fn assert_over_budget(report: &Value, regressions: &Value) {
    let issues = report.field("issues").as_list().unwrap();
    assert!(issues.iter().all(|issue| issue.as_record().is_some()));
    assert!(issues.iter().any(|issue| {
        issue
            .string("message")
            .is_some_and(|message| message.starts_with("screen cost budget: "))
    }));
    let lines = regressions.as_list().unwrap();
    assert!(!lines.is_empty());
    assert!(lines.iter().all(|line| line.as_str().is_some()));
}

#[test]
fn over_budget_screen_reports_cost_in_text_and_cli_json() {
    let dir = Folder::new();
    let file = dir.join("bad.loom");
    let budget = r#"{"cost":{"views":1,"layers":1,"blurs":0,"workPerRow":0,"workPerFrame":0}}"#;
    fs::write(&file, BAD).unwrap();
    fs::write(dir.join("bad.budget.json"), budget).unwrap();

    let reply = check(&file);
    let message = reply.string("message").unwrap();
    for part in ["bad.loom:", "rowMultiplier=", "frameMultiplier=", "reason="] {
        assert!(message.contains(part), "{message}");
    }
    let report = reply.field("report");
    assert_over_budget(report, report.field("costRegressions"));
    assert!(report.field("cost").as_record().is_some());
    assert_eq!(
        report.field("costLimit"),
        json::parse(budget).unwrap().field("cost")
    );
    assert_eq!(report.string("costLimitSource"), Some("bad.budget.json"));

    let output = Command::new(env!("CARGO_BIN_EXE_loomc"))
        .current_dir(&*dir)
        .arg("check")
        .arg(&file)
        .arg("--json")
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let cli = json::parse(std::str::from_utf8(&output.stdout).unwrap()).unwrap();
    assert_eq!(
        cli.field("costRegressions"),
        report.field("costRegressions")
    );
}

#[test]
fn screen_within_budget_has_no_cost_regressions() {
    let dir = Folder::new();
    let file = dir.join("good.loom");
    let budget =
        r#"{"cost":{"views":20,"layers":20,"blurs":20,"workPerRow":20,"workPerFrame":20}}"#;
    fs::write(&file, GOOD).unwrap();
    fs::write(dir.join("good.budget.json"), budget).unwrap();

    let reply = check(&file);
    let report = reply.field("report");
    assert!(report.field("issues").as_list().unwrap().is_empty());
    assert_eq!(
        report.field("costLimit"),
        json::parse(budget).unwrap().field("cost")
    );
    assert_eq!(report.string("costLimitSource"), Some("good.budget.json"));
    assert!(!report.contains("costRegressions"));
}

#[test]
fn two_screens_with_one_budget_keep_file_keys_and_only_show_the_overrun() {
    let dir = Folder::new();
    fs::write(dir.join("first.loom"), BAD).unwrap();
    fs::write(dir.join("second.loom"), GOOD).unwrap();
    fs::write(dir.join("first.budget.json"), r#"{"cost":{"views":1}}"#).unwrap();

    let reply = check(&dir);
    let report = reply.field("report");
    assert_eq!(report.field("files"), &Value::Int(2));
    assert_eq!(report.field("checked"), &Value::Int(2));
    assert!(matches!(report.field("nodes"), Value::Int(_)));
    let costs = report.field("cost").as_record().unwrap();
    assert_eq!(costs.len(), 2);
    let screen = |name: &str| {
        costs
            .iter()
            .find(|(key, _)| Path::new(key.as_ref()).ends_with(name))
            .unwrap()
    };
    let (first, over) = screen("first.loom");
    let (_, within) = screen("second.loom");
    assert!(over.contains("top"));
    assert!(within.as_record().is_some() && !within.contains("top"));
    for field in ["costLimit", "costLimitSource", "costRegressions"] {
        assert_eq!(report.field(field).as_record().unwrap().len(), 1);
    }
    assert_eq!(
        report.field("costLimit").field(first),
        &json::parse(r#"{"views":1}"#).unwrap()
    );
    assert_eq!(
        report.field("costLimitSource").string(first),
        Some("first.budget.json")
    );
    assert_over_budget(report, report.field("costRegressions").field(first));
    let message = reply.string("message").unwrap();
    assert!(message.contains("first.loom: views="), "{message}");
    assert!(!message.contains("second.loom: views="), "{message}");
}
