use loom_compiler::{Record, Value, json, language::Fields};

const RULES: [(&str, &str); 9] = [
    ("alignment", "align"),
    ("clipping", "clip"),
    ("contrast", "contrast"),
    ("fieldInsets", "inset"),
    ("overflow", "overflow"),
    ("overlap", "overlap"),
    ("spacing", "spacing"),
    ("target", "target"),
    ("truncation", "truncat"),
];

pub struct Goal<'a> {
    pub rule: &'static str,
    pub element: Option<&'a str>,
}

impl<'a> Goal<'a> {
    pub fn new(text: &str, element: Option<&'a str>) -> Result<Self, String> {
        let text = text.to_lowercase();
        let mut matches = RULES.iter().filter(|(_, word)| text.contains(word));
        match (matches.next(), matches.next()) {
            (Some((rule, _)), None) => Ok(Self { rule, element }),
            _ => Err(format!(
                "Choose one measurable goal: {}",
                RULES.map(|(rule, _)| rule).join(", ")
            )),
        }
    }

    pub fn covers(&self, rule: &str, element: Option<&str>) -> bool {
        rule == self.rule && self.element.is_none_or(|e| Some(e) == element)
    }

    pub fn proposals(
        &self,
        screen: &str,
        source: Option<&str>,
        element: &str,
        detail: &str,
    ) -> Vec<Value> {
        let site = source.and_then(|s| s.strip_prefix(screen)?.strip_prefix(".loom:"));
        let target = site.map_or_else(|| element.to_owned(), |place| format!("@{place}"));
        if target.is_empty() || target.starts_with('@') && !target.contains(':') {
            return vec![];
        }
        let edit = |fields: &[(&str, &str)]| {
            let mut edit = Record::empty();
            edit.set("element", Value::string(&target));
            for (key, value) in fields {
                edit.set(key, Value::string(value))
            }
            Value::list(vec![Value::Record(edit)])
        };
        let remove = |name| edit(&[("op", "removeModifier"), ("modifier", name)]);
        match self.rule {
            "spacing" => {
                let Some(gap) = detail
                    .split(' ')
                    .find(|word| !word.is_empty())
                    .and_then(|n| n.parse::<f64>().ok())
                else {
                    return vec![];
                };
                let mut values = [4, 6, 8, 10, 12, 14, 16, 20, 30, 0];
                values.sort_by(|a, b| {
                    (f64::from(*a) - gap)
                        .abs()
                        .total_cmp(&(f64::from(*b) - gap).abs())
                });
                values[..2]
                    .iter()
                    .map(|v| {
                        edit(&[
                            ("op", "set"),
                            ("parameter", "spacing"),
                            ("value", &v.to_string()),
                        ])
                    })
                    .collect()
            }
            "truncation" => vec![remove("frame"), remove("lineLimit")],
            "clipping" | "overflow" => vec![remove("frame")],
            "fieldInsets" | "alignment" => vec![remove("padding")],
            _ => vec![],
        }
    }
}

pub fn options(variants: &[Value]) -> Result<Vec<Value>, String> {
    if variants.len() > 12 {
        return Err("Use at most twelve candidate variants".into());
    }
    variants
        .iter()
        .map(|variant| {
            let edits = variant.field("edits");
            if edits.as_list().is_some_and(|items| {
                !items.is_empty()
                    && items.iter().all(|edit| {
                        edit.string("op").is_some()
                            && edit.as_record().is_some_and(|fields| {
                                fields.iter().all(|(_, v)| v.as_str().is_some())
                            })
                    })
            }) {
                Ok(edits.clone())
            } else {
                Err("Each variant needs structural edits".into())
            }
        })
        .collect()
}

pub fn hosted(request: &Value) -> Result<String, String> {
    let goal = Goal::new(
        request.string("goal").unwrap_or_default(),
        request.string("element"),
    )?;
    let choices = if let Some(issues) = request.field("issues").as_list() {
        let id = request.string("id").ok_or("missing screen")?;
        issues
            .iter()
            .filter(|issue| {
                goal.covers(
                    issue.string("rule").unwrap_or_default(),
                    issue.string("element"),
                )
            })
            .take(64)
            .map(|issue| {
                goal.proposals(
                    id,
                    issue.string("source"),
                    issue.string("element").unwrap_or_default(),
                    issue.string("detail").unwrap_or_default(),
                )
            })
            .find(|choices| !choices.is_empty())
            .unwrap_or_default()
    } else {
        options(request.field("variants").as_list().unwrap_or_default())?
    };
    let mut reply = Record::empty();
    reply.set("rule", Value::string(goal.rule));
    reply.set("options", Value::list(choices));
    let mut text = String::new();
    json::write_value(&Value::Record(reply), &mut text);
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goals_keep_site_and_select_the_closest_spacing_in_order() {
        let request = json::parse(r#"{"goal":"fix spacing","id":"s","element":"title","issues":[{"rule":"spacing","element":"label","detail":"0 pts"},{"rule":"spacing","element":"title","source":"s.loom:2:7","detail":"  9 pts"}]}"#).unwrap();
        let result = json::parse(&hosted(&request).unwrap()).unwrap();
        let options = result.field("options").as_list().unwrap();
        let first = &options[0].as_list().unwrap()[0];
        assert_eq!(first.string("element"), Some("@2:7"));
        assert_eq!(first.string("value"), Some("8"));
        assert_eq!(options[1].as_list().unwrap()[0].string("value"), Some("10"));
    }

    #[test]
    fn variants_need_structural_string_edits() {
        for text in [
            r#"{"edits":[]}"#,
            r#"{"edits":[{"op":"set","value":3}]}"#,
            r#"{"edits":[{"element":"x"}]}"#,
        ] {
            assert!(options(&[json::parse(text).unwrap()]).is_err());
        }
        assert!(Goal::new("spacing overlap", None).is_err());
    }
}
