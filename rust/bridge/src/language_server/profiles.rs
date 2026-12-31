use super::runs::field;
use loom_compiler::{Record, Value, changes::record::base64, language::Fields};
use loom_tools::{
    profile::{self, Profile},
    protocol::{encode, object},
};
use std::path::Path;

fn host_profile(path: &Path) -> Result<Value, String> {
    let mut libraries = Vec::new();
    let mut keep = |_: &_, manifest: &Value| libraries.push(manifest.clone());
    let profile = Profile::load_with(path, &mut keep, &mut |_| {})?;
    let text = |text: Option<String>| text.map_or(Value::Null, |text| Value::string(&text));
    let docs = profile.docs.iter().map(|(topic, page)| (topic.as_str().into(), Value::string(page)));
    let contracts = profile.contracts.into_iter().map(|(name, contract)| (name.as_str().into(), contract));
    Ok(object([
        ("name", Value::string(&profile.name)),
        ("prelude", text(profile.prelude)),
        ("preludeDocs", text(profile.prelude_docs)),
        ("referencePrelude", text(profile.reference_prelude)),
        ("docs", Value::Record(Record::from_pairs(docs))),
        ("libraries", Value::list(libraries)),
        ("icons", text(profile.icons.map(|icons| base64(icons.bytes())))),
        ("contracts", Value::Record(Record::from_pairs(contracts))),
    ]))
}

pub(super) fn call(request: &Value) -> Option<Result<String, String>> {
    let read = match request.string("operation")? {
        "hostProfile" => host_profile,
        "library" => |path: &Path| profile::manifest(path).map(|(_, manifest)| manifest),
        _ => return None,
    };
    Some(field(request, "path").and_then(|path| read(Path::new(path))).map(|value| encode(&value)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use loom_compiler::json;

    fn ask(operation: &str, path: &Path) -> Result<Value, String> {
        let request = object([
            ("operation", Value::string(operation)),
            ("path", Value::string(path.to_str().unwrap())),
        ]);
        call(&request).unwrap().map(|answer| json::parse(&answer).unwrap())
    }

    #[test]
    fn a_profile_arrives_whole_and_nothing_outside_its_folder_is_read() {
        let folder = super::super::support::Folder::new();
        let library = r#"{"name":"shop","summary":"S","functions":[]}"#;
        std::fs::write(folder.join("shop.json"), library).unwrap();
        std::fs::write(folder.join("a.md"), "Page").unwrap();
        let profile = |prelude: &str| {
            let source = format!(
                r#"{{"name":"Shop","prelude":"{prelude}","docs":{{"a":"a.md"}},"libraries":["shop.json"]}}"#
            );
            std::fs::write(folder.join("profile.json"), source).unwrap();
            ask("hostProfile", &folder.join(""))
        };
        let read = profile("a.md").unwrap();
        assert_eq!(read.string("name"), Some("Shop"));
        assert_eq!(read.string("prelude"), Some("Page"));
        assert_eq!(read.field("docs").string("a"), Some("Page"));
        assert_eq!(read.field("icons"), &Value::Null);
        assert_eq!(read.field("libraries").as_list().unwrap()[0], json::parse(library).unwrap());
        assert_eq!(ask("library", &folder.join("shop.json")), json::parse(library).ok_or_else(String::new));
        assert_eq!(profile("../a.md").unwrap_err(), "../a.md is outside the profile");
    }
}
