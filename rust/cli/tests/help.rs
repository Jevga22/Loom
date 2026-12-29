#![forbid(unsafe_code)]

use loom_compiler::command::{HELP, USAGE};
use std::process::Command;

#[test]
fn a_tool_with_too_many_words_shows_the_usage() {
    for args in [
        &["tool"][..],
        &["tools", "loom_docs"],
        &["tool", "loom_docs", "{}", "{}"],
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_loomc"))
            .args(args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
        assert_eq!(output.stderr, USAGE.as_bytes(), "{args:?}");
    }
}

#[test]
fn help_matches_the_swift_command_line() {
    for name in ["help", "-h", "--help"] {
        for json in [false, true] {
            let mut command = Command::new(env!("CARGO_BIN_EXE_loomc"));
            command.arg(name);
            if json {
                command.arg("--json");
            }
            let output = command.output().unwrap();
            let expected = if !cfg!(target_os = "macos") {
                USAGE.to_owned()
            } else if json {
                let quoted = loom_tools::docs::quote(HELP.strip_suffix('\n').unwrap());
                format!("{{\"ok\":true,\"usage\":{quoted}}}\n")
            } else {
                HELP.to_owned()
            };
            assert_eq!(output.status.code(), Some(0), "{name}, json={json}");
            assert!(output.stderr.is_empty());
            assert_eq!(output.stdout, expected.as_bytes(), "{name}, json={json}");
            for command in [
                "check",
                "docs",
                "graph",
                "diff",
                "find",
                "ast",
                "export-profile",
            ] {
                assert!(expected.contains(&format!("loomc {command} ")), "{command}");
            }
        }
    }
}

#[test]
fn no_words_are_answered_with_the_usage() {
    let output = Command::new(env!("CARGO_BIN_EXE_loomc")).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    let usage = String::from_utf8(output.stderr).unwrap();
    assert!(usage.contains("usage:"), "{usage}");
}
