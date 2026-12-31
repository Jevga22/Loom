#![forbid(unsafe_code)]

use std::process::{Command, Output, Stdio};

fn loomc(args: &[&str], stdout: Stdio) -> Output {
    Command::new(env!("CARGO_BIN_EXE_loomc"))
        .args(args)
        .stdout(stdout)
        .stderr(Stdio::piped())
        .output()
        .unwrap()
}

#[test]
fn a_reader_that_left_is_not_a_crash() {
    for args in [&["--help"][..], &["docs"], &["docs", "--json"]] {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        let output = loomc(args, writer.into());
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(0), "{args:?}: {errors}");
        assert!(errors.is_empty(), "{args:?}: {errors}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn a_full_disk_is_an_error_message() {
    for args in [&["--help"][..], &["docs"]] {
        let full = std::fs::File::create("/dev/full").unwrap();
        let output = loomc(args, full.into());
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{args:?}: {errors}");
        assert!(
            errors.starts_with("cannot write the output: "),
            "{args:?}: {errors}"
        );
    }
}
