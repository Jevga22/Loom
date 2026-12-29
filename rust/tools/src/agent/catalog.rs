use loom_compiler::{Record, Value, json, language::Fields};
use std::rc::Rc;

const CATALOG: &str = include_str!("../../resources/agent.json");

#[derive(Clone, Copy)]
pub(super) enum Scope {
    Reading,
    Editing,
    Agent,
    Command,
}

impl Scope {
    fn includes(self, name: &str) -> bool {
        match name {
            "loom_docs" | "loom_strings" | "loom_list_screens" | "loom_read_screen"
            | "loom_check" | "loom_graph" => true,
            "loom_write_screen"
            | "loom_edit_screen"
            | "loom_revert_screen"
            | "loom_history"
            | "loom_undo"
            | "loom_redo"
            | "loom_goto"
            | "loom_read_components"
            | "loom_write_components"
            | "loom_revert_components" => !matches!(self, Self::Reading),
            "loom_ast" | "loom_budget" | "loom_contract_test" | "loom_diff" | "loom_task"
            | "loom_previews" | "loom_render" | "loom_query" | "loom_tree" | "loom_why" => {
                matches!(self, Self::Agent | Self::Command)
            }
            _ => {
                matches!(self, Self::Agent)
                    || matches!(self, Self::Command) && cfg!(target_os = "macos")
            }
        }
    }
}

pub(super) fn specs(scope: Scope) -> Vec<Value> {
    let example = if matches!(scope, Scope::Command) {
        "app.settings"
    } else {
        ""
    };
    entries(scope, example)
}

fn entries(scope: Scope, example: &str) -> Vec<Value> {
    let mut quoted = String::new();
    json::write_value(&Value::string(example), &mut quoted);
    let all =
        json::parse(&CATALOG.replace("{exampleScreenID}", &quoted[1..quoted.len() - 1])).unwrap();
    all.as_list()
        .unwrap()
        .iter()
        .filter(|entry| {
            entry
                .string("name")
                .is_some_and(|name| scope.includes(name))
        })
        .cloned()
        .collect()
}

pub(super) fn topics<'a>(pages: impl Iterator<Item = (&'a str, &'a str)>) -> String {
    let list = pages
        .map(|(topic, page)| {
            let title = page
                .split([
                    '\r', '\n', '\u{000b}', '\u{000c}', '\u{0085}', '\u{2028}', '\u{2029}',
                ])
                .find_map(|line| line.strip_prefix("# "));
            title.map_or_else(|| topic.to_owned(), |title| format!("{topic} ({title})"))
        })
        .collect::<Vec<_>>();
    if list.is_empty() {
        String::new()
    } else {
        format!(" Host topics: {}.", list.join(", "))
    }
}

fn object<const N: usize>(pairs: [(&str, Value); N]) -> Value {
    Value::Record(Record::from_pairs(
        pairs.into_iter().map(|(key, value)| (key.into(), value)),
    ))
}

pub(super) fn schemas(entries: Vec<Value>, extra: &str) -> Value {
    Value::list(
        entries
            .into_iter()
            .map(|spec| {
                let mut properties = spec
                    .field("parameters")
                    .as_list()
                    .unwrap()
                    .iter()
                    .map(|entry| {
                        let values = entry.as_list().unwrap();
                        (
                            values[0].as_str().unwrap().into(),
                            object([
                                ("type", values[1].clone()),
                                ("description", values[2].clone()),
                            ]),
                        )
                    })
                    .collect::<Vec<(Rc<str>, Value)>>();
                properties.sort_by(|a, b| a.0.cmp(&b.0));
                let schema = object([
                    ("type", Value::string("object")),
                    ("properties", Value::Record(Record::from_pairs(properties))),
                    ("required", spec.field("required").clone()),
                ]);
                let mut description = spec.string("description").unwrap().to_string();
                if spec.string("name") == Some("loom_docs") {
                    description.push_str(extra)
                }
                object([
                    ("name", spec.field("name").clone()),
                    ("description", Value::string(&description)),
                    ("input_schema", schema),
                ])
            })
            .collect(),
    )
}

pub fn bind(request: &Value) -> Result<String, String> {
    let extra = topics(
        request
            .field("topics")
            .as_list()
            .unwrap_or_default()
            .iter()
            .filter_map(|pair| {
                let [name, page] = pair.as_list()? else {
                    return None;
                };
                Some((name.as_str()?, page.as_str()?))
            }),
    );
    let scope = match request.string("scope") {
        Some("topics") => return Ok(extra),
        Some("reading") => Scope::Reading,
        Some("editing") => Scope::Editing,
        Some("agent") => Scope::Agent,
        _ => return Err("unknown tool catalog".into()),
    };
    let mut entries = entries(scope, request.string("example").unwrap_or_default());
    let result = if request.field("schemas").is_truthy() {
        schemas(entries, &extra)
    } else {
        if !extra.is_empty() {
            let docs = entries
                .iter_mut()
                .find(|entry| entry.string("name") == Some("loom_docs"))
                .ok_or("missing loom_docs")?;
            let description = format!("{}{extra}", docs.string("description").unwrap_or_default());
            if let Value::Record(row) = docs {
                row.set("description", Value::string(&description));
            }
        }
        Value::list(entries)
    };
    let mut output = String::new();
    json::write_value(&result, &mut output);
    Ok(output)
}

pub fn host(scope: &str) -> Result<String, String> {
    bind(&object([("scope", Value::string(scope))]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_uses_host_topic_titles_and_quoted_example_id() {
        let request = object([
            ("scope", Value::string("reading")),
            ("schemas", Value::Bool(true)),
            ("example", Value::string("a\"b")),
            (
                "topics",
                Value::list(vec![
                    Value::list(vec![
                        Value::string("first"),
                        Value::string("Intro\r# Title\rBody"),
                    ]),
                    Value::list(vec![Value::string("second"), Value::string("")]),
                ]),
            ),
        ]);
        let data = bind(&request).unwrap();
        let result = json::parse(&data).unwrap();
        let rows = result.as_list().unwrap();
        assert!(
            rows[0]
                .string("description")
                .unwrap()
                .ends_with(" Host topics: first (Title), second.")
        );
        assert_eq!(
            rows[3]
                .field("input_schema")
                .field("properties")
                .field("id")
                .string("description"),
            Some("screen id, e.g. a\"b")
        );
    }

    #[test]
    fn host_catalogs_keep_tool_and_parameter_order() {
        for (scope, count) in [("reading", 6), ("editing", 16), ("agent", 33)] {
            let data = host(scope).unwrap();
            let entries = json::parse(&data).unwrap();
            let rows = entries.as_list().unwrap();
            assert_eq!(rows.len(), count);
            assert_eq!(rows[0].string("name"), Some("loom_docs"));
            assert_eq!(rows[3].string("name"), Some("loom_read_screen"));
            assert_eq!(
                rows[3].field("parameters").as_list().unwrap()[0]
                    .as_list()
                    .unwrap()[2]
                    .as_str(),
                Some("screen id, e.g. ")
            );
            assert_eq!(
                rows[1].field("parameters").as_list().unwrap()[0]
                    .as_list()
                    .unwrap()[0]
                    .as_str(),
                Some("query")
            );
            for row in rows {
                for parameter in row.field("parameters").as_list().unwrap() {
                    let fields = parameter.as_list().unwrap();
                    assert_eq!(fields.len(), 3);
                    assert!(fields.iter().all(|field| field.as_str().is_some()));
                }
            }
        }
        assert!(host("other").is_err());
    }
}
