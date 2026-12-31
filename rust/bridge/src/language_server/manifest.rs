use loom_compiler::{Value, json, language::Fields};

fn count(bytes: &mut Vec<u8>, n: usize) {
    bytes.extend_from_slice(&(n as u32).to_le_bytes());
}

fn text(bytes: &mut Vec<u8>, value: &Value) {
    if let Some(s) = value.as_str() {
        count(bytes, s.len());
        bytes.extend_from_slice(s.as_bytes());
    } else {
        bytes.extend_from_slice(&u32::MAX.to_le_bytes());
    }
}

fn list(bytes: &mut Vec<u8>, value: &Value, write: impl Fn(&mut Vec<u8>, &Value)) {
    if let Some(items) = value.as_list() {
        count(bytes, items.len());
        for item in items {
            write(bytes, item);
        }
    } else {
        bytes.extend_from_slice(&u32::MAX.to_le_bytes());
    }
}

pub(super) fn standard() -> Option<Vec<u8>> {
    let libraries = loom_compiler::libraries::STANDARD;
    let mut bytes = Vec::with_capacity(libraries.len());
    bytes.push(0);
    count(&mut bytes, libraries.lines().count());
    for line in libraries.lines() {
        pack(&mut bytes, &json::read(line.as_bytes(), 65_536, 24, true)?);
    }
    Some(bytes)
}

fn pack(bytes: &mut Vec<u8>, root: &Value) {
    for key in ["name", "summary", "binding"] {
        text(bytes, root.field(key));
    }
    list(bytes, root.field("functions"), |out, function| {
        for key in ["name", "kind", "access", "summary"] {
            text(out, function.field(key));
        }
        count(out, function.integer("optional").unwrap_or_default() as usize);
        list(out, function.field("parameters"), text);
        list(out, function.field("parameterDetails"), |out, detail| {
            text(out, detail.field("name"));
            text(out, detail.field("type"));
            out.push(u8::from(matches!(detail.field("nullable"), Value::Bool(true))));
        });
        text(out, function.field("permission"));
        text(out, function.field("returnType"));
        list(out, function.field("examples"), text);
        text(out, function.field("sensitive"));
    });
}
