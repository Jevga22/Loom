use super::steps;
use loom_compiler::{Value, language::Fields};

pub(super) fn call(request: &Value) -> Result<String, String> {
    let keys = request.field("keys").as_list().ok_or("missing keys")?;
    let keys = keys
        .iter()
        .map(Value::as_str)
        .collect::<Option<Vec<_>>>()
        .ok_or("invalid key")?;
    let count = request
        .integer("count")
        .and_then(|n| usize::try_from(n).ok())
        .ok_or("missing count")?;
    let name = request.string("name").ok_or("missing name")?;
    steps::validate(name, count, &keys, request.field("unary").is_truthy())?;
    Ok(String::new())
}
