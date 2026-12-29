use crate::{Document, Value};
use std::fmt::Write;

fn source(doc: &Document, file: &str) -> Option<String> {
    let entries = doc.meta.get("shaders")?.as_record()?;
    let mut blocks = entries
        .iter()
        .filter_map(|(name, value)| {
            let fields = value.as_record()?;
            let source = fields.get("source")?.as_str()?;
            fields.get("kind")?.as_str()?;
            let line = fields.get("line").and_then(Value::as_int).unwrap_or(1);
            Some((name, line, source))
        })
        .collect::<Vec<_>>();
    if blocks.is_empty() {
        return None;
    }
    blocks.sort_unstable_by_key(|b| b.0);
    metal_source(file, blocks.into_iter().map(|(_, line, s)| (line, s)))
}

pub fn metal_source<'a>(file: &str, blocks: impl Iterator<Item = (i64, &'a str)>) -> Option<String> {
    let mut text = include_str!("header.metal").to_owned();
    for (line, s) in blocks {
        writeln!(text, "#line {line} \"{file}\"\n{s}").ok()?;
    }
    Some(text)
}

pub fn embed_library(doc: &mut Document, file: &str) -> Result<(), String> {
    if let Some(text) = source(doc, file) {
        let bytes = build(&text, file)?;
        doc.meta.set("shaderLibrary", Value::String(crate::standard::base64_encode(&bytes).into()));
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
pub fn build(_: &str, _: &str) -> Result<Vec<u8>, String> {
    Err("Embedding Metal shaders requires the macOS Metal toolchain".into())
}

#[cfg(any(target_os = "macos", test))]
fn first_error(log: &str, file: &str) -> Option<String> {
    let (line, column, message) = diagnostic(log, file)?;
    Some(format!("{line}:{column}: Metal: {message}"))
}

pub fn diagnostic<'a>(log: &'a str, file: &str) -> Option<(i64, i64, &'a str)> {
    for (start, _) in log.match_indices(file) {
        let Some(at) = log[start + file.len()..].strip_prefix(':') else { continue };
        let Some((line, rest)) = at.split_once(':') else { continue };
        let Some((column, message)) = rest.split_once(": error: ") else { continue };
        if [line, column].iter().all(|text| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit())) {
            let line = line.parse::<i64>().unwrap_or(0);
            let column = column.parse::<i64>().unwrap_or(0);
            return Some((line, column, message.split('\n').next().unwrap_or_default()));
        }
    }
    None
}

#[cfg(target_os = "macos")]
pub fn build(text: &str, file: &str) -> Result<Vec<u8>, String> {
    use std::{
        fs,
        os::unix::fs::DirBuilderExt,
        path::Path,
        process::Command,
        sync::atomic::{AtomicU64, Ordering},
    };
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let request = NEXT.fetch_add(1, Ordering::Relaxed);
    let folder = std::env::temp_dir().join(format!("loomc-{}-{request}", std::process::id()));
    fs::DirBuilder::new().mode(0o700).create(&folder).map_err(|e| e.to_string())?;
    let run = |args: &[&str], input: &Path, output: &Path| {
        let result = Command::new("/usr/bin/xcrun")
            .args(["-sdk", "macosx"])
            .args(args)
            .arg(input)
            .arg("-o")
            .arg(output)
            .output()
            .map_err(|e| e.to_string())?;
        if !result.status.success() {
            return Err(String::from_utf8_lossy(&result.stderr).trim().to_owned());
        }
        Ok(())
    };
    let result = (|| {
        let metal = folder.join("shaders.metal");
        let air = folder.join("shaders.air");
        let lib = folder.join("shaders.metallib");
        fs::write(&metal, text).map_err(|e| e.to_string())?;
        run(&["metal", "-ffast-math", "-c"], &metal, &air).map_err(|log| first_error(&log, file).unwrap_or(log))?;
        run(&["metallib"], &air, &lib)?;
        fs::read(lib).map_err(|e| e.to_string())
    })();
    let _ = fs::remove_dir_all(&folder);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn metal_diagnostic_uses_document_location() {
        let log = "test.loom:1:3: warning: foo\ntest.loom:4:8: error: invalid type\nother.loom:9:0: error: second";
        assert_eq!(first_error(log, "test.loom").as_deref(), Some("4:8: Metal: invalid type"));
        assert_eq!(first_error(log, "file.loom"), None);
    }

    #[test]
    fn shaders_in_meta_sort_skip_invalid_and_default_line() {
        use crate::Record;
        let empty_doc = || Document {
            title: "".into(),
            state: Vec::new(),
            exprs: Vec::new(),
            actions: Vec::new(),
            nodes: Vec::new(),
            root: 0,
            functions: Vec::new(),
            handlers: Vec::new(),
            sources: Box::new([]),
            meta: Record::empty(),
            extra: None,
        };
        let alpha = Record::from_pairs([
            ("source".into(), Value::string("LOOM_FILL(alpha) {}")),
            ("kind".into(), Value::string("fill")),
            ("args".into(), Value::Int(2)),
            ("colors".into(), Value::list(vec![Value::Int(0), Value::Int(1)])),
            ("line".into(), Value::Int(4)),
        ]);
        let beta = Record::from_pairs([
            ("source".into(), Value::string("LOOM_COLOR_EFFECT(beta) {}")),
            ("kind".into(), Value::string("color")),
            ("args".into(), Value::Int(1)),
            ("colors".into(), Value::list(vec![])),
            ("line".into(), Value::Int(9)),
        ]);
        let invalid = Record::from_pairs([("source".into(), Value::string("missing kind"))]);
        let mut doc = empty_doc();
        doc.meta.set(
            "shaders",
            Value::Record(Record::from_pairs([
                ("beta".into(), Value::Record(beta)),
                ("invalid".into(), Value::Record(invalid)),
                ("bad".into(), Value::string("not a record")),
                ("alpha".into(), Value::Record(alpha)),
            ])),
        );
        let text = source(&doc, "screen.loom").unwrap();
        assert!(text.ends_with("#line 4 \"screen.loom\"\nLOOM_FILL(alpha) {}\n#line 9 \"screen.loom\"\nLOOM_COLOR_EFFECT(beta) {}\n"));

        assert_eq!(source(&empty_doc(), "screen.loom"), None);

        let mut non_record = empty_doc();
        non_record.meta.set("shaders", Value::Int(1));
        assert_eq!(source(&non_record, "screen.loom"), None);

        let mut minimal = empty_doc();
        minimal.meta.set(
            "shaders",
            Value::Record(Record::from_pairs([(
                "min".into(),
                Value::Record(Record::from_pairs([
                    ("source".into(), Value::string("s")),
                    ("kind".into(), Value::string("fill")),
                ])),
            )])),
        );
        assert!(source(&minimal, "screen.loom").unwrap().ends_with("#line 1 \"screen.loom\"\ns\n"));
    }

    #[test]
    fn program_formats_header_and_line_directives() {
        let header = include_str!("header.metal");
        let text = metal_source("card.loom", [(5, "LOOM_FILL(glow) { return half4(1); }")].into_iter()).unwrap();
        assert!(text.starts_with(header));
        assert!(text.ends_with("#line 5 \"card.loom\"\nLOOM_FILL(glow) { return half4(1); }\n"));
    }

    #[test]
    fn first_error_parses_diagnostics_and_escapes_filenames() {
        let log = "screen.loom:3:1: warning: unused parameter\nother.loom:4:2: error: wrong file\nscreen.loom:12:7: error: use of undeclared identifier 'x'\nscreen.loom:20:1: error: second error";
        assert_eq!(diagnostic(log, "screen.loom"), Some((12, 7, "use of undeclared identifier 'x'")));

        let special_file = "a+b.(test)[1].loom";
        assert_eq!(
            diagnostic(&format!("prefix {special_file}:99:4: error: boom"), special_file),
            Some((99, 4, "boom"))
        );
        assert_eq!(diagnostic("screen.loom:2:3: error: \nnext", "screen.loom"), Some((2, 3, "")));
        assert_eq!(diagnostic("screen.loom:1:1: warning: only warning", "screen.loom"), None);
        assert_eq!(diagnostic("screen.loom:x:1: error: non-numeric", "screen.loom"), None);
        assert_eq!(diagnostic("", "screen.loom"), None);
    }
}
