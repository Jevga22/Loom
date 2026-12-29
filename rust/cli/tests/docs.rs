#![forbid(unsafe_code)]

mod program;
#[path = "program/shop.rs"]
mod shop;

use loom_tools::{Value, json, protocol::Fields};
use program::{Folder, loomc, write};

fn docs(folder: &Folder, args: &[&str]) -> String {
    let answer = loomc(folder, &[&["docs"], args].concat());
    assert_eq!(answer.code, Some(0), "{args:?}: {}", answer.stderr);
    assert_eq!(answer.stderr, "", "{args:?}");
    answer.stdout
}

fn json(folder: &Folder, args: &[&str], code: i32, keys: &[&str]) -> Value {
    let answer = loomc(folder, &[&["docs"], args, &["--json"]].concat());
    assert_eq!(answer.code, Some(code), "{args:?}: {}", answer.stdout);
    assert_eq!(answer.stderr, "", "{args:?}");
    let answer = json::parse(&answer.stdout).unwrap();
    let fields = answer.as_record().unwrap().iter();
    let mut found: Vec<_> = fields.map(|(key, _)| &**key).collect();
    found.sort_unstable();
    assert_eq!(found, keys, "{args:?}");
    assert_eq!(answer.field("ok"), &Value::Bool(code == 0), "{args:?}");
    answer
}

fn has_topic(list: &Value, topic: &str) -> bool {
    let topics = list.field("topics").as_list().unwrap();
    topics.iter().any(|name| name.as_str() == Some(topic))
}

#[test]
fn the_topics_a_page_a_name_and_a_search_are_read() {
    let folder = Folder::new();
    let list = docs(&folder, &[]);
    assert!(
        list.starts_with("topics: ") && list.contains("start"),
        "{list}"
    );
    assert!(!docs(&folder, &["start"]).is_empty());
    assert!(docs(&folder, &["prelude"]).contains("No host profile is loaded"));
    assert!(docs(&folder, &["Toggle"]).contains("Toggle"));
    assert!(!docs(&folder, &["search", "sticky"]).is_empty());
    let missing = loomc(&folder, &["docs", "definitely_not_a_real_loom_topic_xyz"]);
    assert_eq!(missing.code, Some(1));
    assert!(
        missing.stderr.contains("nothing named"),
        "{}",
        missing.stderr
    );
}

#[test]
fn the_docs_answer_in_json() {
    let folder = Folder::new();
    assert!(has_topic(
        &json(&folder, &[], 0, &["ok", "topics"]),
        "start"
    ));
    let entry = json(&folder, &["search", "sticky"], 0, &["ok", "text", "topic"]);
    assert_eq!(entry.string("topic"), Some("search sticky"));
    assert!(entry.string("text").unwrap().contains("sticky"));
    for wrong in [
        ["definitely_not_a_real_loom_topic_xyz"].as_slice(),
        &["start", "--profile", "missing"],
    ] {
        json(&folder, wrong, 1, &["error", "ok"]);
    }
}

#[test]
fn an_exported_profile_brings_its_own_pages() {
    let folder = Folder::new();
    shop::profile(&folder);
    let exported = loomc(&folder, &["export-profile", "shop", "--profile", "host"]);
    assert_eq!(exported.code, Some(0), "{}", exported.stderr);
    let page = |args: &[&str]| docs(&folder, &[args, &["--profile", "shop"]].concat());
    assert!(page(&["prelude"]).contains("PriceBadge"));
    let mut libraries = page(&["libraries"]);
    assert!(libraries.contains("shop"));
    for part in 2..=8 {
        if libraries.contains("shop.price") {
            break;
        }
        libraries += &page(&["libraries", &part.to_string()]);
    }
    assert!(libraries.contains("shop.price"));
    assert!(page(&["reference"]).contains("Loom reference"));
    assert!(page(&["shopguide", "checkout"]).contains("Always show the currency."));
}

#[test]
fn the_guide_of_a_repository_and_a_library_file_are_read() {
    let repo = Folder::new();
    write(&repo, "docs/tools/cli.md", "# Shared CLI Guide\n");
    let path = ["--repo", repo.to_str().unwrap()];
    assert!(docs(&repo, &path).contains("cli"));
    assert!(has_topic(&json(&repo, &path, 0, &["ok", "topics"]), "cli"));
    let guide = [&["cli"], &path[..]].concat();
    assert_eq!(docs(&repo, &guide), "# Shared CLI Guide\n");
    let entry = json(&repo, &guide, 0, &["ok", "text", "topic"]);
    assert_eq!(entry.string("topic"), Some("cli"));
    assert_eq!(entry.string("text"), Some("# Shared CLI Guide\n"));

    write(
        &repo,
        "cart.json",
        r#"{"name":"cart","summary":"Cart actions.","functions":[{"name":"cart.checkout","parameters":[],"optional":0,"kind":"action","access":"public","summary":"Checks out."}]}"#,
    );
    let found = (1..=8).any(|part| {
        let page = [
            "docs",
            "libraries",
            &part.to_string(),
            "--library",
            "cart.json",
        ]
        .map(String::from);
        let page: Vec<_> = page
            .iter()
            .map(String::as_str)
            .filter(|&word| word != "1")
            .collect();
        loomc(&repo, &page).stdout.contains("cart.checkout")
    });
    assert!(found);
}
