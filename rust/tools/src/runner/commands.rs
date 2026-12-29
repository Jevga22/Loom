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
use loom_compiler::{NodeKind, PropKey, syntax::Expr};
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
    pub(super) fn hidden_reason(
        &self,
        i: usize,
        id: &str,
        with_duplicates: bool,
        reach: Option<super::drive::Reach>,
    ) -> Option<String> {
        let (frame, visible) = match &reach {
            Some(reach) => (reach.frame, reach.visible.is_some()),
            None => self.viewport.bounds(i),
        };
        if visible && !self.ancestors(i).any(|j| self.hidden(j)) {
            return None;
        }
        let duplicates = if with_duplicates {
            self.duplicates(id)
        } else {
            String::new()
        };
        if let Some(ancestor) = self.ancestors(i).find(|&j| self.hidden(j)) {
            let who = if ancestor == i {
                "it".into()
            } else {
                let name = self
                    .property(ancestor, PropKey::Id)
                    .and_then(|v| v.as_str().map(str::to_owned))
                    .filter(|s| !s.is_empty());
                format!(
                    "{} around it",
                    name.map(|s| format!("#{s}"))
                        .unwrap_or_else(|| "a view".into())
                )
            };
            return Some(format!(
                "{who} is hidden or fully transparent{duplicates}"
            ));
        }
        let whole = |v: f64| {
            if v.is_finite() {
                v.clamp(-1_000_000., 1_000_000.) as i64
            } else {
                0
            }
        };
        let place = format!(
            "x {}, y {}, {}×{}",
            whole(frame.x),
            whole(frame.y),
            whole(frame.width),
            whole(frame.height)
        );
        if !(frame.width > 0. && frame.height > 0.) {
            return Some(format!("it has no size ({place}){duplicates}"));
        }
        let (vw, vh) = (self.viewport.size.width, self.viewport.size.height);
        if !(vw > 0.
            && vh > 0.
            && frame.x < vw
            && frame.y < vh
            && frame.x + frame.width > 0.
            && frame.y + frame.height > 0.)
        {
            return Some(format!(
                "it is outside the {}×{} viewport ({place}); scroll to it with scroll(…) or set width and height in the mock file{duplicates}",
                whole(vw),
                whole(vh)
            ));
        }
        let clipped = match reach {
            Some(reach) => reach.clipped_by.map(|(i, scrolls)| (Some(i), scrolls)),
            None => self.viewport.clipping_ancestor(i),
        };
        if let Some((ancestor, scrolls)) = clipped {
            let name = ancestor
                .and_then(|j| self.property(j, PropKey::Id))
                .and_then(|v| v.as_str().map(str::to_owned))
                .filter(|s| !s.is_empty())
                .map(|s| format!("#{s}"))
                .unwrap_or_else(|| {
                    if scrolls {
                        "its scroll view".into()
                    } else {
                        "a clipping view around it".into()
                    }
                });
            return Some(format!(
                "it is clipped by {name} ({place}); scroll to it with scroll(…, id:){duplicates}"
            ));
        }
        Some(format!("it is not visible ({place}){duplicates}"))
    }
    fn existing(&self, id: &str, verb: &str) -> Result<usize, String> {
        self.index(id).ok_or_else(||format!("cannot {verb} #{id}: no element has this id. Rows of a lazy List exist only near the viewport; scroll(…) first"))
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
                let verb = if menu { "open the menu of" } else { "tap" };
                let i = match target {
                    Some(i) => i,
                    None => self.existing(id, verb)?,
                };
                if !menu && self.runtime.instances()[i].kind == NodeKind::Segments as u8 {
                    return Err(format!(
                        "cannot tap #{id}: it is a Segments control, and a tap does not say which segment; use select(\"{id}\", index)"
                    ));
                }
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
                    None => self.existing(id, "type into")?,
                };
                if let Some(reason) = self.test_obstacle(i, id, true)? {
                    return Err(format!("cannot type into #{id}: {reason}"));
                }
                let kind = self.runtime.instances()[i].kind;
                let secret = self
                    .property(i, PropKey::SecretField)
                    .is_some_and(|v| v.as_str().is_some_and(|s| !s.is_empty()));
                if kind != NodeKind::TextField as u8
                    && kind != NodeKind::SearchField as u8
                    && !(kind == NodeKind::CodeField as u8 && secret)
                {
                    return Err(format!(
                        "cannot type into #{id}: it is not a TextField or SearchField"
                    ));
                }
                if self.flag(i, PropKey::Disabled) {
                    return Err(format!("cannot type into #{id}: it is disabled"));
                }
                let mut text = self.text(i);
                plan.check_target()?;
                text.push_str(plan.text);
                if !self.enter(i, PropKey::Text, Value::string(&text))? {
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
                    None => self.existing(id, "select in")?,
                };
                if self.runtime.instances()[i].kind != NodeKind::Segments as u8 {
                    return Err(format!(
                        "cannot select in #{id}: it is not a Segments control"
                    ));
                }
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
                    None => self.existing(id, "swipe")?,
                };
                let Some(row) = self.target(i, PropKey::OnReveal) else {
                    return Err(format!(
                        "cannot swipe #{id}: neither it nor a view around it has .reveal(…) {{ … }}"
                    ));
                };
                let reveal = self.property(row, PropKey::Reveal).unwrap_or_default();
                let options = ["leading", "trailing"]
                    .iter()
                    .flat_map(|k| reveal.field(k).as_list().unwrap_or_default())
                    .filter_map(|v| v.string("id"))
                    .collect::<Vec<_>>();
                if !options.iter().any(|id| loom_strings::equal(id, option)) {
                    return Err(format!(
                        "#{id} has no swipe action \"{option}\"; its actions: {}",
                        options.join(", ")
                    ));
                }
                if self.flag(row, PropKey::Disabled) {
                    return Err(format!("cannot swipe #{id}: the row is disabled"));
                }
                self.activate(row, PropKey::OnReveal, &[Value::string(option)])
            }
            "focus" => {
                let id = plan.id;
                let i = match target {
                    Some(i) => i,
                    None => self.existing(id, "focus")?,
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
                    None => self.existing(id, "move")?,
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
