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
    if let Some(index) = request.field("index").as_finite_double() {
        steps::select_index(name, index, count, || {
            request.string("text").unwrap_or_default().to_owned()
        })?;
        return Ok(String::new());
    }
    let keys = request.field("keys").as_list().ok_or("missing keys")?;
    let keys = keys
        .iter()
        .map(Value::as_str)
        .collect::<Option<Vec<_>>>()
        .ok_or("invalid key")?;
    steps::validate(name, count, &keys, request.field("unary").is_truthy())?;
    Ok(String::new())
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

pub(super) fn plan(bytes: &[u8]) -> Option<Result<String, String>> {
    packet::unpacked(bytes, 2_000_000, |value| {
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
