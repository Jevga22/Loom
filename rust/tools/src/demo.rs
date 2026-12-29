use loom_compiler::{Record, Value, language::Fields};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

const MAX_FILES: usize = 512;
const INVALID: &str = "unsupported demo manifest";

pub fn safe(path: &str) -> bool {
    path.len() <= 240
        && path.split('/').all(|part| {
            !part.is_empty()
                && !part.starts_with('.')
                && part
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-' | b'+'))
        })
}

fn pages(manifest: &Value) -> Option<&[Value]> {
    let entries = manifest.field("pages").as_list()?;
    (manifest.integer("format")? == 1 && entries.len() <= 512).then_some(entries)
}

fn modules(entry: &Value) -> Option<&[Value]> {
    match entry.field("modules") {
        Value::Null => Some(&[]),
        value => value.as_list().filter(|items| items.len() <= 64),
    }
}

fn page(entry: &Value, files: &mut BTreeSet<String>) -> Option<Value> {
    let path = entry.string("path")?;
    let folder = path.rsplit_once('/').map_or("", |(folder, _)| folder);
    let mut result = Record::empty();
    for key in ["id", "title", "section", "summary", "path"] {
        result.set(key, Value::string(entry.string(key)?));
    }
    files.insert(path.into());
    let mut imports = Vec::new();
    let mut valid = safe(path);
    for module in modules(entry)? {
        let file = module.string("file")?;
        let relative = if folder.is_empty() {
            file.to_owned()
        } else {
            format!("{folder}/{file}")
        };
        valid &= safe(&relative);
        let mut m = Record::empty();
        m.set("import", Value::string(module.string("import")?));
        m.set("file", Value::string(&relative));
        imports.push(Value::Record(m));
        files.insert(relative);
    }
    result.set("modules", Value::list(imports));
    let mut images = Record::empty();
    if !matches!(entry.field("images"), Value::Null) {
        let entries = entry
            .field("images")
            .as_record()
            .filter(|record| record.len() <= 16)?;
        for (name, image) in entries.iter() {
            let file = image.as_str()?;
            files.insert(file.into());
            if safe(file) {
                images.set(name, image.clone());
            }
        }
    }
    result.set("images", Value::Record(images));
    Some(if valid {
        Value::Record(result)
    } else {
        Value::Null
    })
}

fn inventory(manifests: &[Value], reading: bool) -> Result<Value, String> {
    let mut files = BTreeSet::new();
    let mut items = Vec::new();
    for manifest in manifests {
        for entry in pages(manifest).ok_or(INVALID)? {
            let item = page(entry, &mut files).ok_or(INVALID)?;
            if reading && !matches!(item, Value::Null) {
                items.push(item);
            }
        }
    }
    if reading {
        return Ok(Value::list(items));
    }
    if files.len() > MAX_FILES || files.iter().any(|path| !safe(path)) {
        return Err(INVALID.into());
    }
    Ok(Value::list(
        files.iter().map(|file| Value::string(file)).collect(),
    ))
}

fn install(root: &Path, staging: &str, backup: &str) -> std::io::Result<()> {
    if !staging.starts_with("staging-")
        || !backup.starts_with("previous-")
        || [staging, backup]
            .iter()
            .any(|s| !safe(s) || s.contains('/'))
    {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    let target = root.join("current");
    let previous = root.join(backup);
    let saved = target.exists();
    if saved {
        if previous.try_exists()? {
            return Err(std::io::ErrorKind::AlreadyExists.into());
        }
        fs::rename(&target, &previous)?;
    }
    if let Err(error) = fs::rename(root.join(staging), &target) {
        if saved {
            let _ = fs::rename(&previous, &target);
        }
        return Err(error);
    }
    if saved {
        let _ = fs::remove_dir_all(previous);
    }
    Ok(())
}

pub fn request(input: &Value) -> Result<Value, String> {
    if let Some(path) = input.string("path") {
        return Ok(Value::Bool(safe(path)));
    }
    if let Some(root) = input.string("root") {
        install(
            Path::new(root),
            input.string("staging").ok_or(INVALID)?,
            input.string("backup").ok_or(INVALID)?,
        )
        .map_err(|e| e.to_string())?;
        return Ok(Value::Bool(true));
    }
    if let Some(manifests) = input.field("manifests").as_list() {
        return inventory(manifests, false);
    }
    inventory(std::slice::from_ref(input.field("manifest")), true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transfer_collects_relative_modules_and_orders_duplicate_files_once() {
        let sample = br#"{"format":1,"pages":[{"id":"x","section":"s","title":"t","summary":"","path":"demo/a.loom","modules":[{"import":"m","file":"m.loom"}],"images":{"first":"z.png","second":"z.png"}}]}"#;
        let entry = loom_compiler::json::read(sample, 100, 12, true).unwrap();
        let files = inventory(&[entry.clone(), entry], false).unwrap();
        assert_eq!(
            files
                .as_list()
                .unwrap()
                .iter()
                .map(|value| value.as_str().unwrap())
                .collect::<Vec<_>>(),
            ["demo/a.loom", "demo/m.loom", "z.png"]
        );
    }

    #[test]
    fn bad_image_skipped_on_read_but_refuses_install() {
        let sample = br#"{"format":1,"pages":[{"id":"x","section":"s","title":"t","summary":"","path":"demo/a.loom","images":{"first":"../z.png","second":"z.png"}}]}"#;
        let manifest = loom_compiler::json::read(sample, 100, 12, true).unwrap();
        let documents = [manifest];
        assert!(inventory(&documents, false).is_err());
        let entries = inventory(&documents, true).unwrap();
        let images = entries.as_list().unwrap()[0].field("images");
        assert_eq!(images.string("first"), None);
        assert_eq!(images.string("second"), Some("z.png"));
    }
}
