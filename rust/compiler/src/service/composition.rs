use super::{
    Ask, Capture, Libraries, Options, Output, Prelude, Record, SourceMap, Trust, Value, codegen, encode, json,
    optional, prelude, record,
};
use crate::{ActionOp, CompileError, Document, PropKey, PropValue, skin};
use std::collections::{BTreeSet, HashMap};

type Result<T> = std::result::Result<T, CompileError>;

fn invalid() -> CompileError {
    CompileError::new("Invalid skin composition", 1, 1)
}

fn field<'a>(object: &'a Record, key: &str) -> Result<&'a str> {
    object.get(key).and_then(Value::as_str).ok_or_else(invalid)
}

fn entries<'a>(object: &'a Record, key: &str) -> Result<&'a Record> {
    object.get(key).and_then(Value::as_record).ok_or_else(invalid)
}

fn flag(object: &Record, key: &str) -> bool {
    matches!(object.get(key), Some(Value::Bool(true)))
}

fn events<'a>(ops: &'a [ActionOp], seen: &mut Vec<(&'a str, usize)>) {
    for op in ops {
        match op {
            ActionOp::Emit { name, args } => {
                seen.push((name, args.len()));
            }
            ActionOp::Animate { ops, .. } | ActionOp::Timer { ops, .. } => events(ops, seen),
            ActionOp::IfElse { then, otherwise, .. } => {
                events(then, seen);
                events(otherwise, seen);
            }
            _ => {}
        }
    }
}

fn verify(c: &Record, doc: &Document, bindings: &[String]) -> Result<()> {
    let name = field(c, "name")?;
    let fail = |message| CompileError::new(format!("{name} {message}"), 1, 1);
    if doc.state.len() != bindings.len()
        || doc
            .state
            .iter()
            .zip(bindings)
            .any(|(s, key)| !loom_strings::equal(&s.name, key) || s.initial.as_str() != Some(""))
        || !doc.sources.is_empty()
        || !doc.functions.is_empty()
        || !doc.handlers.is_empty()
    {
        return Err(fail("must be presentation only: no state, sources, handlers or library calls".to_owned()));
    }
    let mut seen = Vec::new();
    for action in &doc.actions {
        events(&action.ops, &mut seen);
    }
    let allowed = entries(c, "events")?;
    seen.sort_by(|a, b| loom_strings::order(a.0, b.0));
    for emits in seen.chunk_by(|a, b| loom_strings::equal(a.0, b.0)) {
        let event = emits[0].0;
        let arities: BTreeSet<_> = emits.iter().map(|e| e.1).collect();
        let Some(values) = allowed.get(event).and_then(Value::as_list) else {
            return Err(fail(format!("emits {event}, which its contract doesn't list")));
        };
        let counts: Vec<_> = values.iter().filter_map(Value::as_int).collect();
        if arities.iter().any(|&n| !counts.contains(&(n as i64))) {
            let found: Vec<_> = arities.into_iter().collect();
            return Err(fail(format!("emits {event} with {found:?} arguments, the contract allows {counts:?}")));
        }
    }
    for (key, prop, label) in
        [("ids", PropKey::Id, "element id"), ("roles", PropKey::AccessibilityRole, "accessibility role")]
    {
        let needed = c.get(key).and_then(Value::as_list).ok_or_else(invalid)?;
        for value in needed {
            let text = value.as_str().ok_or_else(invalid)?;
            if (prop == PropKey::Id && text.is_empty())
                || !doc
                    .nodes
                    .iter()
                    .any(|node| matches!(node.prop(prop), Some(PropValue::Constant(Value::String(v))) if loom_strings::equal(v, text)))
            {
                return Err(fail(format!("lost the {label} {text}")));
            }
        }
    }
    Ok(())
}

pub(super) fn check(contract: &Record, ready: &Prelude, spent: &mut usize, ask: Ask) -> Result<()> {
    let name = field(contract, "name")?;
    let sample = field(contract, "sample")?;
    let (mut source, bindings) = skin::probe_declarations(sample)?;
    source.push_str(&format!("{name}({sample})"));
    *spent += 1000;
    let fail = |error: String| {
        CompileError::new(format!("{name} doesn't compile with the contract's sample props: {error}"), 1, 1)
    };
    if source.len() > 1 << 20 {
        return Err(fail("1:1: source is larger than 1 MiB".into()));
    }
    let options = Options {
        trust: Trust::User,
        prelude: Some(ready),
        libraries: &Libraries::default(),
        resolver: None,
        source_id: None,
        lints: false,
        pixels: false,
    };
    let mut steps = 0;
    let capture = Capture::Service(&mut SourceMap::new(), &mut Vec::new(), &mut steps);
    let probe = codegen::compile(&source, &options, false, None, None, None, capture);
    *spent += steps;
    let doc = probe.map_err(|e| fail(e.to_string()))?.document;
    let encoded = doc.encoded().map_err(|_| fail("1:1: cannot encode the compiled document".into()))?;
    ask(4, encoded).ok_or_else(|| fail("invalid compiled document".into()))?;
    if doc.sources.len() > 32 {
        return Err(fail("1:1: too many source subscriptions".into()));
    }
    verify(contract, &doc, &bindings)
}

#[derive(Default)]
struct Budget {
    bytes: usize,
    steps: usize,
    probes: usize,
    parses: usize,
    refusal: Option<String>,
}

fn question(ask: Ask, request: Value) -> Result<Option<String>> {
    let bytes = ask(3, encode(&request)).ok_or_else(invalid)?;
    let value = json::read(&bytes, 4, 2, true).ok_or_else(invalid)?;
    match value {
        Value::Null => Ok(None),
        Value::String(value) => Ok(Some(value.to_string())),
        _ => Err(invalid()),
    }
}

impl Budget {
    fn refused(&mut self, ask: Ask, name: &str) -> Result<bool> {
        self.refusal = question(
            ask,
            record([
                ("name", name.into()),
                ("bytes", Value::Int(self.bytes as i64)),
                ("steps", Value::Int(self.steps as i64)),
            ]),
        )?;
        Ok(self.refusal.is_some())
    }
}

struct LayerPrelude {
    text: codegen::Bundle,
    prepared: Option<String>,
}

impl LayerPrelude {
    fn new(text: &str) -> Self {
        Self { text: codegen::Bundle::new(text), prepared: None }
    }

    fn candidate(
        &self,
        definition: &str,
        probe: Option<&Record>,
        budget: &mut Budget,
        ask: Ask,
    ) -> Result<Option<String>> {
        let original;
        let source = match (&self.prepared, probe) {
            (None, None) => return Ok(None),
            (Some(text), _) => text,
            (None, Some(_)) => {
                original = self.text.text();
                prelude(&original)?;
                &original
            }
        };
        let next = codegen::Bundle::appending(source, definition);
        let ready = prelude(&next)?;
        if let Some(contract) = probe {
            budget.probes += 1;
            check(contract, &ready, &mut budget.steps, ask)?;
        }
        Ok(Some(next))
    }

    fn commit(&mut self, name: &str, definition: &str, prepared: Option<String>) {
        self.prepared = prepared;
        self.text.append(name, definition);
    }
}

impl Output {
    pub(super) fn compose(&mut self, request: &Record, ask: Ask) -> Result<()> {
        let layers = request.get("layers").and_then(Value::as_list).ok_or_else(invalid)?;
        let contracts = entries(request, "contracts")?;
        let mut open = LayerPrelude::new(field(request, "source")?);
        let mut protected = LayerPrelude::new(field(request, "protectedBase")?);
        let mut has_protected = false;
        let mut current = HashMap::new();
        let mut implementations = Record::empty();
        let mut failures = Record::empty();
        let mut budget = Budget::default();
        'layers: for (index, layer) in layers.iter().enumerate() {
            let layer = layer.as_record().ok_or_else(invalid)?;
            let id = field(layer, "id")?;
            let official = flag(layer, "official");
            let versions = entries(layer, "versions")?;
            let prefix = if index + 1 == layers.len() { "component.".to_owned() } else { format!("component.{id}.") };
            let mut components: Vec<_> = entries(layer, "components")?.iter().collect();
            components.sort_by(|a, b| loom_strings::order(a.0, b.0));
            for (key, value) in components {
                let name = &**key;
                let source = value.as_str().ok_or_else(invalid)?;
                let definition = question(ask, record([("name", name.into())]))?;
                let contract = contracts.get(name).and_then(Value::as_record);
                let resolved = match (definition.as_deref(), contract) {
                    (Some(_), None) => {
                        let reply = ask(3, encode(&record([("name", name.into()), ("legacy", value.clone())])))
                            .ok_or_else(invalid)?;
                        let value = json::read(&reply, 4, 2, true).ok_or_else(invalid)?;
                        if let Some(text) = value.as_str() {
                            Ok(text.to_owned())
                        } else {
                            Err(field(value.as_record().ok_or_else(invalid)?, "error")?.to_owned())
                        }
                    }
                    (definition, _) => {
                        let version = definition.and_then(|_| contract?.get("version")?.as_int());
                        let wanted = versions.get(name).and_then(Value::as_int);
                        skin::layer_contract(
                            name,
                            version,
                            wanted,
                            contract.is_some_and(|c| flag(c, "protected")),
                            official,
                        )
                        .and_then(|_| {
                            let original = definition.ok_or_else(invalid)?;
                            let base = current
                                .get(loom_strings::canonical(name).as_ref())
                                .map(String::as_str)
                                .unwrap_or(original);
                            skin::implementation(source, original, base)
                        })
                        .map_err(|e| e.to_string())
                    }
                };
                let result = match resolved {
                    Ok(text) => {
                        budget.bytes += text.len();
                        if budget.refused(ask, name)? {
                            break 'layers;
                        }
                        let secure = contract.is_some_and(|c| flag(c, "protected"));
                        let probe = contract.filter(|_| flag(request, "checking") || !official);
                        if probe.is_some() {
                            budget.parses += usize::from(open.prepared.is_none())
                                + usize::from(secure && protected.prepared.is_none());
                        }
                        let mut commit = |budget: &mut Budget| {
                            let next = open.candidate(&text, probe, budget, ask)?;
                            if secure {
                                let checked = protected.candidate(&text, probe, budget, ask)?;
                                protected.commit(name, &text, checked);
                                has_protected = true;
                            }
                            open.commit(name, &text, next);
                            Ok::<_, CompileError>(())
                        };
                        match commit(&mut budget) {
                            Ok(()) if contract.is_none() => continue,
                            Ok(()) => {
                                current.insert(loom_strings::canonical(name), text);
                                implementations.set(name, id.into());
                                Ok(())
                            }
                            Err(e) => Err(e.to_string()),
                        }
                    }
                    Err(error) => Err(error),
                };
                if let Err(message) = result {
                    failures.set(&format!("{prefix}{name}"), Value::string(&message));
                }
                if budget.refused(ask, name)? {
                    break 'layers;
                }
            }
        }
        self.fields.push((
            "composition",
            record([
                ("prelude", Value::string(&open.text.text())),
                ("protectedPrelude", optional(has_protected.then(|| protected.text.text()).as_deref())),
                ("failures", Value::Record(failures)),
                ("implementations", Value::Record(implementations)),
                ("bytes", Value::Int(budget.bytes as i64)),
                ("steps", Value::Int(budget.steps as i64)),
                ("probes", Value::Int(budget.probes as i64)),
                ("preludeParses", Value::Int(budget.parses as i64)),
                ("refusal", optional(budget.refusal.as_deref())),
            ]),
        ));
        Ok(())
    }
}
