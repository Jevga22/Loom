use super::elements::{Advice, Elements};
use super::{
    expression::{self, Resolver, evaluate},
    screen::Screen,
    values::with_inputs,
};
use crate::{
    Value,
    fixture::Step,
    protocol::Fields,
    scenario,
};
use loom_compiler::{PropKey, syntax::Expr};
use super::steps;
use loom_runtime::session::Event;

pub(super) use super::steps::Args;

impl<'a> Args<'a> {
    pub fn read(step: &'a Step, resolver: &impl Resolver) -> Result<Self, String> {
        let mut args = Self::new(&step.name);
        for (k, e) in &step.arguments {
            let value = evaluate(e, resolver)?;
            if let Some(k) = k {
                args.named.insert(k.clone(), value);
            } else {
                args.pos.push(value)
            }
        }
        Ok(args)
    }
}

fn same_arguments(expected: &[Value], actual: &[Value]) -> bool {
    expected.len() == actual.len()
        && expected.iter().zip(actual).all(|(a, b)| {
            std::mem::discriminant(a) == std::mem::discriminant(b) && loom_compiler::vm::equal(a, b)
        })
}

impl Screen<'_> {
    fn expect(&mut self, e: &Expr) -> Result<(), String> {
        let resolver = super::screen::ScreenResolver(std::cell::RefCell::new(&mut *self));
        let value = evaluate(e, &resolver)?;
        if value.is_truthy() {
            return self.settle();
        }
        let message = expression::failure(e, &resolver)
            .unwrap_or_else(|_| format!("{} is {}", expression::source(e), value.text()));
        Err(format!("expectation failed: {message}"))
    }
    pub fn command(&mut self, step: &Step) -> Result<(), String> {
        if step.name == "expect"
            && let [(None, e)] = step.arguments.as_slice()
        {
            return self.expect(e);
        }
        let args = Args::read(step, &super::screen::ScreenResolver(std::cell::RefCell::new(&mut *self)))?;
        self.execute(args)
    }
    /// Calls the page's `invoke` handler with `value`; a page without one is left as it is.
    pub(crate) fn start_with(&mut self, value: &Value) -> Result<(), String> {
        if !self.doc.handlers.iter().any(|h| &*h.name == "invoke") {
            return Ok(());
        }
        with_inputs(&[value], |args| self.step(&[Event::Handler("invoke", args)]))
    }
    pub fn action(&mut self, v: &Value) -> Result<(), String> {
        let Some((name, value)) = v
            .as_record()
            .filter(|r| r.len() == 1)
            .and_then(|r| r.iter().next())
        else {
            return Err("each scenario action must contain one command".into());
        };
        let mut args = Args::new(name);
        match (&**name, value) {
            ("expect", Value::String(s)) => return self.expect(&scenario::expression(s)?),
            ("set", Value::Record(fields)) => {
                args.named = fields
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.clone()))
                    .collect()
            }
            ("handle", Value::Record(fields)) => {
                let Some(handler) = fields.get("name").filter(|_| {
                    fields
                        .iter()
                        .all(|(k, _)| matches!(k.as_ref(), "name" | "args"))
                }) else {
                    return Err(
                        "a handle action is {\"handle\": \"name\"} or {\"handle\": {\"name\": \"name\", \"args\": […]}}"
                            .into(),
                    );
                };
                args.pos.push(handler.clone());
                if let Some(extra) = fields.get("args") {
                    args.named.insert("args".into(), extra.clone());
                }
            }
            (_, Value::List(items)) => args.pos = items.as_ref().clone(),
            _ => args.pos.push(value.clone()),
        }
        self.execute(args)
    }
    fn test_obstacle(
        &mut self,
        i: usize,
        id: &str,
        with_duplicates: bool,
    ) -> Result<Option<String>, String> {
        let reach = self.transformed_reach(i)?;
        Ok(self.hidden_reason(i, id, with_duplicates, reach))
    }
    pub(super) fn hidden_reason(&self, i: usize, id: &str, with_duplicates: bool, reach: Option<super::drive::Reach>) -> Option<String> {
        let reach = reach.unwrap_or_else(|| {
            let (frame, is_visible) = self.viewport.bounds(i);
            let clipped_by = if is_visible { None } else { self.viewport.clipping_ancestor(i) };
            super::drive::Reach { frame, visible: is_visible.then_some(frame), clipped_by }
        });
        let reason = self.obstacle(i, &reach, &Advice {
            outside: "scroll to it with scroll(…) or set width and height in the mock file",
            clipped: "scroll to it with scroll(…, id:)",
        })?;
        Some(if with_duplicates { reason + &self.duplicates(id) } else { reason })
    }
    fn existing(&self, id: &str, command: &str) -> Result<usize, String> {
        self.index(id).ok_or_else(|| steps::missing(command, id))
    }
    fn target(&self, i: usize, key: PropKey) -> Option<usize> {
        self.ancestors(i)
            .find(|j| self.prop(*j, key).is_some_and(|p| p.action.is_some()))
    }
    pub(super) fn activate(
        &mut self,
        i: usize,
        key: PropKey,
        values: &[Value],
    ) -> Result<(), String> {
        with_inputs(&values.iter().collect::<Vec<_>>(), |args| {
            self.step(&[Event::ActivateWith {
                instance: i as u32,
                property: key as u16,
                arguments: args,
            }])
        })
    }
    pub(super) fn enter(&mut self, i: usize, key: PropKey, value: Value) -> Result<bool, String> {
        let binding = self
            .prop(i, key)
            .and_then(|p| p.binding)
            .or_else(|| self.prop(i, PropKey::Binding).and_then(|p| p.binding));
        let change = self.prop(i, PropKey::OnChange).and_then(|p| p.action);
        if binding.is_none() && change.is_none() {
            return Ok(false);
        }
        with_inputs(&[&value], |args| {
            let mut events = Vec::new();
            if let Some(slot) = binding {
                events.push(Event::Set(slot, args[0]))
            }
            if change.is_some() {
                events.push(Event::ActivateWith {
                    instance: i as u32,
                    property: PropKey::OnChange as u16,
                    arguments: args,
                })
            }
            self.step(&events)
        })?;
        Ok(true)
    }

    fn type_into(
        &mut self,
        i: usize,
        kind: u8,
        secret: bool,
        input: &str,
    ) -> Result<bool, String> {
        use loom_compiler::NodeKind;
        if kind == NodeKind::CodeField as u8 {
            return self.type_code(i, input, secret);
        }
        if secret {
            return self.type_secret_text(i, input);
        }
        if kind == NodeKind::KeyEntry as u8 {
            return self.type_key_entry(i, input);
        }
        let mut text = self.text(i);
        text.push_str(input);
        self.enter(i, PropKey::Text, Value::string(&text))
    }

    fn type_secret_text(&mut self, i: usize, input: &str) -> Result<bool, String> {
        if self
            .prop(i, PropKey::OnChange)
            .and_then(|p| p.action)
            .is_none()
        {
            return Ok(false);
        }
        let identity = self.runtime.instances()[i].identity;
        let entry = self.secret_values.entry(identity).or_default();
        entry.push_str(input);
        let length = entry.encode_utf16().count() as i64;
        let report = crate::protocol::object([
            ("kind", Value::string("type")),
            ("length", Value::Int(length)),
        ]);
        self.activate(i, PropKey::OnChange, &[report])?;
        Ok(true)
    }

    fn type_key_entry(&mut self, i: usize, input: &str) -> Result<bool, String> {
        if self
            .prop(i, PropKey::OnChange)
            .and_then(|p| p.action)
            .is_none()
        {
            return Ok(false);
        }
        let record = crate::protocol::object([
            ("kind", Value::string("insert")),
            ("text", Value::string(input)),
        ]);
        self.activate(i, PropKey::OnChange, &[record])?;
        Ok(true)
    }

    fn type_code(&mut self, i: usize, input: &str, secret: bool) -> Result<bool, String> {
        use loom_runtime::controls::{
            characters::Characters, code_entry::CodeEntry, field::Grapheme,
        };
        struct DecimalDigits;
        impl Characters for DecimalDigits {
            fn non_ascii(&self, text: &str) -> Option<std::borrow::Cow<'_, [Grapheme]>> {
                Some(std::borrow::Cow::Owned(
                    text.chars()
                        .map(|ch| {
                            let decimal = ch.is_ascii_digit().then(|| (ch as u8) - b'0');
                            Grapheme {
                                bytes: ch.len_utf8(),
                                number: decimal.is_some() || ch.is_numeric(),
                                decimal,
                                ..Default::default()
                            }
                        })
                        .collect(),
                ))
            }
        }
        let binding = self.prop(i, PropKey::Binding).and_then(|p| p.binding);
        let change = self.prop(i, PropKey::OnChange).and_then(|p| p.action);
        let submit = self.prop(i, PropKey::OnTap).and_then(|p| p.action);
        if !secret && binding.is_none() && change.is_none() {
            return Ok(false);
        }
        if secret && change.is_none() && submit.is_none() {
            return Ok(false);
        }
        let mut at = i;
        let identity = self.runtime.instances()[at].identity;
        let count = self
            .property(at, PropKey::Columns)
            .and_then(|v| v.as_finite_double())
            .map_or(1, |n| (n as usize).max(1));
        let current = if secret {
            self.secret_values.get(&identity).cloned().unwrap_or_default()
        } else {
            self.text(at)
        };
        let mut entry = CodeEntry::default();
        entry.resize(count as i32).map_err(|e| format!("{e:?}"))?;
        entry
            .show(&DecimalDigits, &current)
            .map_err(|e| format!("{e:?}"))?;
        entry.focused = Some(entry.resting_focus());
        let digits =
            CodeEntry::sanitized(&DecimalDigits, input, usize::MAX).map_err(|e| format!("{e:?}"))?;
        for digit in digits.bytes() {
            let Some(cell) = entry.focused else { break };
            entry.set(Some(digit - b'0'), cell);
            let (next, submits) = entry.advance(cell);
            entry.focused = Some(next.unwrap_or(cell));
            let code = entry.code();
            if secret {
                self.secret_values.insert(identity, code.clone());
            }
            let binding = if secret {
                None
            } else {
                self.prop(at, PropKey::Binding).and_then(|p| p.binding)
            };
            let change = self.prop(at, PropKey::OnChange).and_then(|p| p.action);
            if binding.is_some() || change.is_some() {
                let report = if secret {
                    crate::protocol::object([
                        ("kind", Value::string("type")),
                        ("length", Value::Int(code.encode_utf16().count() as i64)),
                    ])
                } else {
                    crate::protocol::object([
                        ("code", Value::string(&code)),
                        ("kind", Value::string("type")),
                    ])
                };
                let value = Value::string(&code);
                with_inputs(&[&value, &report], |args| {
                    let mut events = Vec::new();
                    if let Some(slot) = binding {
                        events.push(Event::Set(slot, args[0]))
                    }
                    if change.is_some() {
                        events.push(Event::ActivateWith {
                            instance: at as u32,
                            property: PropKey::OnChange as u16,
                            arguments: &args[1..2],
                        })
                    }
                    self.step(&events)
                })?;
            }
            let Some(current_at) = self.follow(at, identity) else {
                break;
            };
            at = current_at;
            if !secret && binding.is_some() {
                entry
                    .show(&DecimalDigits, &self.text(at))
                    .map_err(|e| format!("{e:?}"))?;
            }
            if submits && entry.complete() {
                if self.prop(at, PropKey::OnTap).and_then(|p| p.action).is_some() {
                    if secret {
                        self.activate(at, PropKey::OnTap, &[])?;
                    } else {
                        self.activate(at, PropKey::OnTap, &[Value::string(&code)])?;
                    }
                }
                break;
            }
            if self.flag(at, PropKey::Disabled) || self.flag(at, PropKey::Busy) {
                break;
            }
        }
        Ok(true)
    }

    pub(super) fn drive(
        &mut self,
        name: &str,
        target: Option<usize>,
        values: Vec<Value>,
    ) -> Result<(), String> {
        let mut args = Args::new(name);
        args.pos = values;
        self.dispatch(args, target)
    }
    fn execute(&mut self, args: Args<'_>) -> Result<(), String> {
        self.dispatch(args, None)
    }
    fn dispatch(&mut self, args: Args<'_>, target: Option<usize>) -> Result<(), String> {
        self.settled = false;
        let waits = args.name == "advance";
        self.perform(args, target)?;
        if waits || !self.settled {
            self.settle()?
        }
        Ok(())
    }
    fn perform(&mut self, args: Args<'_>, target: Option<usize>) -> Result<(), String> {
        let plan = args.plan()?;
        match args.name {
            "set" => {
                self.set(&args.named)
            }
            "advance" => {
                self.advance(plan.number)
            }
            "handle" => {
                let name = plan.id;
                let values = args.arguments()?.unwrap_or_default();
                let Some(handler) = self
                    .doc
                    .handlers
                    .iter()
                    .find(|h| loom_strings::equal(&h.name, name))
                else {
                    return Err(format!("unknown handler {name}"));
                };
                with_inputs(&values.iter().collect::<Vec<_>>(), |a| {
                    self.step(&[Event::Handler(&handler.name, a)])
                })
            }
            "expect" => {
                if args.pos[0].is_truthy() {
                    Ok(())
                } else {
                    Err(format!("expectation failed (got {})", args.pos[0].text()))
                }
            }
            "expectEvent" | "expectCall" => {
                let name = plan.id;
                let source = if args.name == "expectEvent" {
                    &self.events
                } else {
                    &self.calls
                };
                let values = args.arguments()?;
                let count = source
                    .iter()
                    .filter(|(n, v)| {
                        loom_strings::equal(n, name) && values.is_none_or(|a| same_arguments(a, v))
                    })
                    .count();
                super::steps::expect_count(args.name, name, args.named.get("count").unwrap_or(&Value::Int(1)), count)
            }
            "tap" | "menu" => {
                let id = plan.id;
                let menu = args.name == "menu";
                let verb = steps::verb(args.name);
                let i = match target {
                    Some(i) => i,
                    None => self.existing(id, args.name)?,
                };
                steps::check_kind(args.name, id, self.runtime.instances()[i].kind)?;
                let reach = self.transformed_reach(i)?;
                let prepared = reach.is_some();
                if let Some(reason) = self.hidden_reason(i, id, !menu, reach) {
                    return Err(format!("cannot {verb} #{id}: {reason}"));
                }
                plan.check_target()?;
                let local = plan.point;
                if prepared {
                    self.prepared_pointer(i, id, local, menu)
                } else {
                    self.pointer(i, id, local, menu)
                }
            }
            "type" => {
                let id = plan.id;
                let i = match target {
                    Some(i) => i,
                    None => self.existing(id, args.name)?,
                };
                if let Some(reason) = self.test_obstacle(i, id, true)? {
                    return Err(format!("cannot type into #{id}: {reason}"));
                }
                let kind = self.runtime.instances()[i].kind;
                let secret = self
                    .property(i, PropKey::SecretField)
                    .is_some_and(|v| v.as_str().is_some_and(|s| !s.is_empty()));
                steps::typing(id, kind, secret, self.flag(i, PropKey::Disabled))?;
                plan.check_target()?;
                let typed = self.with_input_privacy(i, plan.text, |screen| {
                    screen.type_into(i, kind, secret, plan.text)
                })?;
                if !typed {
                    return Err(format!(
                        "cannot type into #{id}: it has no text: $binding or onChange, or its secret field is not on screen"
                    ));
                }
                Ok(())
            }
            "select" => {
                let id = plan.id;
                let i = match target {
                    Some(i) => i,
                    None => self.existing(id, args.name)?,
                };
                steps::check_kind(args.name, id, self.runtime.instances()[i].kind)?;
                if let Some(reason) = self.test_obstacle(i, id, false)? {
                    return Err(format!("cannot select in #{id}: {reason}"));
                }
                plan.check_target()?;
                let index = plan.number;
                let count = self
                    .property(i, PropKey::Steps)
                    .and_then(|v| v.as_list().map(<[_]>::len))
                    .unwrap_or(0);
                super::steps::select_index(id, index, count, || args.pos[1].text())?;
                if !self.select(i, index as usize)? {
                    return Err(format!("cannot select in #{id}: it is disabled or busy"));
                }
                Ok(())
            }
            "swipe" => {
                let id = plan.id;
                let option = plan.text;
                let i = match target {
                    Some(i) => i,
                    None => self.existing(id, args.name)?,
                };
                let row = self.target(i, PropKey::OnReveal).ok_or_else(|| steps::no_reveal(id))?;
                let reveal = self.property(row, PropKey::Reveal).unwrap_or_default();
                let options = ["leading", "trailing"]
                    .iter()
                    .flat_map(|k| reveal.field(k).as_list().unwrap_or_default())
                    .filter_map(|v| v.string("id"))
                    .collect::<Vec<_>>();
                steps::swipe(id, option, options, self.flag(row, PropKey::Disabled))?;
                self.activate(row, PropKey::OnReveal, &[Value::string(option)])
            }
            "focus" => {
                let id = plan.id;
                let i = match target {
                    Some(i) => i,
                    None => self.existing(id, args.name)?,
                };
                if let Some(reason) = self.test_obstacle(i, id, false)? {
                    return Err(format!("cannot focus #{id}: {reason}"));
                }
                self.focus(i)
            }
            "key" => {
                self.key(plan.id)
            }
            "scroll" => {
                let target = if plan.first {
                    (0..self.runtime.instances().len()).find(|&i| {
                        self.viewport.scrollable(i)
                            && self.viewport.active(i)
                            && !self.ancestors(i).any(|n| self.flag(n, PropKey::Hidden))
                    })
                } else {
                    self.index(plan.id)
                };
                let i = target
                    .filter(|&i| self.viewport.scrollable(i))
                    .ok_or("no matching scroll element")?;
                plan.check_target()?;
                let by = plan.number - if plan.absolute { self.viewport.position(i) } else { 0. };
                if self.viewport.scroll(i, by) {
                    self.layout()?;
                    self.advance(0.)?
                }
                Ok(())
            }
            "move" => {
                let index = plan.number as i64;
                let id = plan.id;
                let i = match target {
                    Some(i) => i,
                    None => self.existing(id, args.name)?,
                };
                self.move_row(i, id, index)
            }
            _ => unreachable!(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{check::Environment, files, json, runner::prepare, scenario::Scenario};
    use loom_compiler::Options;

    #[test]
    fn handle_action_object_requires_name_and_rejects_unknown_keys() {
        let env = Environment::default();
        let options = Options {
            libraries: &env.libraries,
            trust: env.trust,
            prelude: env.prelude.as_ref(),
            resolver: None,
            source_id: None,
            lints: false,
            pixels: false,
        };
        let compiled = files::compile_file(
            r#"state count = 0
on saved(n) { count = count + (n ?? 1) }
Text(count).id("count")
"#,
            &options,
            false,
        )
        .unwrap();
        let page = prepare(
            compiled.document,
            &env.libraries,
            &env,
            compiled.document_functions,
        )
        .unwrap();
        let expected =
            r#"a handle action is {"handle": "name"} or {"handle": {"name": "name", "args": […]}}"#;
        let scenario = Scenario::default();

        Screen::run(&page, &scenario, |screen| {
            let unknown_key = json::parse(r#"{"handle":{"name":"saved","arg":[1]}}"#).unwrap();
            assert_eq!(screen.action(&unknown_key).unwrap_err(), expected);

            let missing_name = json::parse(r#"{"handle":{"args":[1]}}"#).unwrap();
            assert_eq!(screen.action(&missing_name).unwrap_err(), expected);

            for raw in [
                r#"{"handle":"saved"}"#,
                r#"{"handle":{"name":"saved"}}"#,
                r#"{"handle":{"name":"saved","args":[2]}}"#,
            ] {
                let action = json::parse(raw).unwrap();
                screen.action(&action).unwrap();
            }
            screen.command(&crate::fixture::parse("test \"t\" { expect(count == 4) }", "test").unwrap()[0].steps[0])
        })
        .unwrap();
    }
}
