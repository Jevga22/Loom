use super::steps;
use loom_compiler::{Value, language::Fields};

pub(super) fn call(request: &Value) -> Result<String, String> {
    let name = request.string("name").ok_or("missing name")?;
    let count = request
        .integer("count")
        .and_then(|n| usize::try_from(n).ok())
        .ok_or("missing count")?;
    if let Some(kind) = request.string("function") {
        use loom_compiler::DocumentFunction;
        let function = match kind {
            "pure" => Some(DocumentFunction::Pure {
                index: 0,
                arity: request
                    .integer("arity")
                    .and_then(|n| usize::try_from(n).ok())
                    .ok_or("missing arity")?,
            }),
            "async" | "action" => Some(DocumentFunction::Action {
                asynchronous: kind == "async",
            }),
            "higherOrder" => Some(DocumentFunction::HigherOrder),
            _ => None,
        };
        steps::invocation(name, count, function, || kind == "handler")?;
        return Ok(String::new());
    }
    if let Some(command) = request.string("expectation") {
        steps::expect_count(command, name, request.field("expected"), count)?;
        return Ok(String::new());
    }
    Err("missing step operation".into())
}

use loom_runtime::session::{Input, packet};

fn scalar(input: Input<'_>) -> Value {
    match input {
        Input::Bool(v) => Value::Bool(v),
        Input::Int(v) => Value::Int(v),
        Input::Double(v) => Value::Double(v),
        Input::Text(v) => Value::string(v),
        Input::List(_) => Value::list(Vec::new()),
        _ => Value::Null,
    }
}

fn field<'a>(fields: &'a [(&str, Input<'a>)], key: &str) -> Option<Input<'a>> {
    fields
        .iter()
        .find_map(|(name, input)| (*name == key).then_some(*input))
}

fn swipe<'a>(id: &str, option: &str, reveal: Input<'a>, disabled: bool) -> Result<String, String> {
    let Input::Record(fields) = reveal else {
        return Err(steps::no_reveal(id));
    };
    let options = ["leading", "trailing"]
        .into_iter()
        .filter_map(|key| match field(fields, key)? {
            Input::List(items) => Some(items),
            _ => None,
        })
        .flatten()
        .filter_map(|item| {
            let Input::Record(option) = item else {
                return None;
            };
            let Input::Text(id) = field(option, "id")? else {
                return None;
            };
            Some(id)
        })
        .collect();
    steps::swipe(id, option, options, disabled)?;
    Ok(String::new())
}

fn target(command: &str, id: &str, fields: &[Input<'_>]) -> Option<Result<String, String>> {
    let [
        Input::Int(kind),
        Input::Bool(secret),
        Input::Bool(disabled),
        reason,
        Input::Int(duplicates),
        issue,
        Input::Double(index),
        Input::Int(count),
        Input::Text(text),
    ] = fields
    else {
        return None;
    };
    Some((|| {
        let kind = u8::try_from(*kind).map_err(|_| steps::missing(command, id))?;
        steps::check_kind(command, id, kind)?;
        if let Input::Text(reason) = reason {
            let suffix = steps::duplicates(id, *duplicates as usize);
            return Err(format!(
                "cannot {} #{id}: {reason}{suffix}",
                steps::verb(command)
            ));
        }
        if command == "type" {
            steps::typing(id, kind, *secret, *disabled)?;
        }
        if let Input::Text(issue) = issue {
            return Err(issue.to_string());
        }
        if command == "select" {
            steps::select_index(id, *index, *count as usize, || text.to_string())?;
        }
        Ok(String::new())
    })())
}

pub(super) fn plan(bytes: &[u8]) -> Option<Result<String, String>> {
    packet::unpacked(bytes, 2_000_000, |value| {
        if let Input::List(
            [
                Input::Bool(setup),
                Input::Text(name),
                Input::List(pos),
                Input::Record(named),
            ],
        ) = value
        {
            let keys = named.iter().map(|(k, _)| *k).collect::<Vec<_>>();
            let args = pos.iter().copied().map(scalar).collect::<Vec<_>>();
            return Some(steps::identifier(name, &args, &keys, *setup).map(str::to_owned));
        }
        if let Input::List(
            [
                Input::Text("reveal"),
                Input::Text(id),
                Input::Text(option),
                reveal,
                Input::Bool(disabled),
            ],
        ) = value
        {
            return Some(swipe(id, option, *reveal, *disabled));
        }
        if let Input::List([Input::Text(name), Input::Text(id), fields @ ..]) = value {
            return target(name, id, fields);
        }
        let Input::List([Input::Text(name), Input::List(pos), Input::Record(fields)]) = value
        else {
            return None;
        };
        let args = steps::Args {
            name,
            pos: pos.iter().copied().map(scalar).collect(),
            named: fields
                .iter()
                .map(|(k, v)| (k.to_string(), scalar(*v)))
                .collect(),
        };
        Some(command(&args))
    })?
}

fn command(args: &steps::Args<'_>) -> Result<String, String> {
    use loom_compiler::{Record, json};
    let steps::Plan {
        id: target,
        number,
        issue: deferred,
        point,
        text,
        absolute,
        first,
    } = args.plan()?;
    let mut result = Record::empty();
    result.set("id", Value::string(target));
    result.set("number", Value::Double(number));
    result.set("text", Value::string(text));
    result.set("first", Value::Bool(first));
    result.set("absolute", Value::Bool(absolute));
    if let Some(point) = point {
        result.set(
            "point",
            Value::list(vec![Value::Double(point.x), Value::Double(point.y)]),
        );
    }
    if let Some(message) = deferred {
        result.set("issue", Value::string(&message));
    }
    let mut out = String::new();
    json::write_value(&Value::Record(result), &mut out);
    Ok(out)
}
