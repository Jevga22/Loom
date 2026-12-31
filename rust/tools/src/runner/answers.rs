use super::deliveries::{self, Script};
use crate::{Value, protocol::Fields};
pub use loom_compiler::libraries::FunctionKind;
use loom_runtime::display::Theme;
use std::collections::BTreeMap;

const COLORS_AT_ONCE: usize = 64;

#[derive(Debug, PartialEq)]
pub struct Reply {
    pub delay: Option<f64>,
    pub handler: Option<String>,
    pub failed: bool,
    pub value: Value,
}

impl Reply {
    fn after(delay: f64, value: Value) -> Self {
        Self { delay: Some(delay), handler: None, failed: false, value }
    }
}

#[derive(Default)]
pub struct Cursors(BTreeMap<String, usize>);

impl Cursors {
    pub fn choose<'s>(&mut self, script: Option<&'s Value>, name: &str, args: &[Value]) -> Result<Option<&'s Value>, String> {
        if let Some(sequence) = script.and_then(|script| script.field("sequence").as_list()) {
            let cursor = self.0.entry(name.to_owned()).or_default();
            let chosen = deliveries::select(cursor, sequence.len(), false).and_then(|at| sequence.get(at));
            return match chosen {
                Some(script) => Ok(Some(script)),
                None => Err(format!("{name}: mock responses exhausted at call {}", *cursor + 1)),
            };
        }
        let table = script.and_then(|script| script.field("byArgument").as_record());
        Ok(match table {
            Some(table) => table.get(&args.first().map(Value::text).unwrap_or_default()),
            None => script,
        })
    }
}

fn records(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_list().unwrap_or_default().iter().filter(|value| value.as_record().is_some())
}

pub fn replies(kind: FunctionKind, name: &str, args: &[Value], script: Option<&Value>) -> Result<Vec<Reply>, String> {
    let wrong = |issue: &str| format!("{name}: {issue}");
    Ok(match (kind, script) {
        (FunctionKind::Source, Some(script)) => {
            let plan = script.envelope();
            let value = if plan.whole { script } else { script.field("value") };
            let now = plan.immediate.then(|| Reply { delay: None, ..Reply::after(0., value.clone()) });
            let later = records(script.field("publish")).map(|publication| {
                let plan = publication.reply(true, false);
                plan.first_error().map_or_else(|| Ok(Reply::after(plan.delay, publication.field("value").clone())), |issue| Err(wrong(issue)))
            });
            now.into_iter().map(Ok).chain(later).collect::<Result<_, _>>()?
        }
        (FunctionKind::Async, None) if name == "time.sleep" => {
            let millis = args.first().and_then(Value::as_double).unwrap_or(0.);
            vec![Reply::after(deliveries::sleep(millis), Value::Bool(true))]
        }
        (FunctionKind::Async, None) => vec![Reply::after(0., Value::Null)],
        (FunctionKind::Async, Some(script)) => {
            let plan = script.envelope();
            let failed = script.contains("error");
            let value = match () {
                () if failed => script.field("error"),
                () if plan.whole => script,
                () => script.field("value"),
            };
            let millis = if plan.delayed { script.millis(false) } else { 0. };
            let delay = deliveries::delay(millis).ok_or_else(|| wrong("delayMs is out of range"))?;
            vec![Reply { failed, ..Reply::after(delay, value.clone()) }]
        }
        (FunctionKind::Action, Some(script)) => {
            let single = Some(script.field("reply")).filter(|reply| reply.as_record().is_some());
            let all = single.into_iter().chain(records(script.field("replies")));
            all.map(|reply| {
                let plan = reply.reply(false, false);
                if let Some(issue) = plan.first_error() {
                    return Err(wrong(issue));
                }
                let handler = plan.handler.map(str::to_owned);
                let handler = handler.unwrap_or_else(|| args.first().map(Value::text).unwrap_or_default());
                Ok(Reply { handler: Some(handler), ..Reply::after(plan.delay, reply.field("args").clone()) })
            })
            .collect::<Result<_, _>>()?
        }
        _ => Vec::new(),
    })
}

pub fn components(theme: &Theme, color: &Value) -> Value {
    let one = |color: &Value| {
        let color = color.as_str().and_then(|name| theme.resolve_color(name));
        color.map_or(Value::Null, |rgba| Value::list(rgba.map(Value::Double).to_vec()))
    };
    match color.as_list() {
        Some(colors) if colors.len() > COLORS_AT_ONCE => Value::Null,
        Some(colors) => Value::list(colors.iter().map(one).collect()),
        None => one(color),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json;

    fn told(kind: FunctionKind, script: &str, args: &[Value]) -> Result<Vec<(Option<f64>, String)>, String> {
        let script = json::parse(script).unwrap();
        let replies = replies(kind, "app.call", args, Some(&script))?;
        Ok(replies.into_iter().map(|reply| {
            let handler = reply.handler.map(|name| format!("{name} ")).unwrap_or_default();
            (reply.delay, format!("{handler}{}{}", if reply.failed { "failed " } else { "" }, reply.value.text()))
        }).collect())
    }

    #[test]
    fn a_script_tells_when_and_what_to_answer() {
        use FunctionKind::{Action, Async, Source};
        let known = |delay, text: &str| (delay, text.to_owned());
        assert_eq!(told(Source, "7", &[]).unwrap(), [known(None, "7")]);
        let published = r#"{"value":1,"publish":[{"value":2,"delayMs":40}]}"#;
        assert_eq!(told(Source, published, &[]).unwrap(), [known(None, "1"), known(Some(40.), "2")]);
        assert_eq!(told(Async, r#"{"value":"ok","delayMs":5}"#, &[]).unwrap(), [known(Some(5.), "ok")]);
        assert_eq!(told(Async, r#"{"error":"no network","delayMs":9}"#, &[]).unwrap(), [known(Some(9.), "failed no network")]);
        let script = r#"{"reply":{"handler":"done"},"replies":[{"handler":"$event","delayMs":3}]}"#;
        let named = [Value::string("picked")];
        let told_replies = told(Action, script, &named).unwrap();
        assert_eq!(told_replies.iter().map(|(delay, text)| (*delay, text.split(' ').next().unwrap())).collect::<Vec<_>>(), [(Some(0.), "done"), (Some(3.), "picked")]);
        assert_eq!(told(Async, r#"{"value":1,"delayMs":-1}"#, &[]).unwrap_err(), "app.call: delayMs is out of range");
        assert_eq!(told(Action, r#"{"reply":{}}"#, &[]).unwrap_err(), "app.call: reply requires a handler and a valid delay");
        assert_eq!(replies(Async, "time.sleep", &[Value::Int(30)], None).unwrap(), [Reply::after(30., Value::Bool(true))]);
    }

    #[test]
    fn a_sequence_ends_and_a_table_reads_the_first_argument() {
        let script = json::parse(r#"{"sequence":[1,2]}"#).unwrap();
        let mut cursors = Cursors::default();
        let mut next = || cursors.choose(Some(&script), "app.call", &[]).map(|script| script.map(Value::text));
        assert_eq!((next(), next()), (Ok(Some("1".into())), Ok(Some("2".into()))));
        assert_eq!(next(), Err("app.call: mock responses exhausted at call 3".into()));
        let table = json::parse(r#"{"byArgument":{"4":"four"}}"#).unwrap();
        let four = cursors.choose(Some(&table), "app.call", &[Value::Int(4)]);
        assert_eq!(four.unwrap().and_then(Value::as_str), Some("four"));
        assert_eq!(cursors.choose(Some(&table), "app.call", &[]), Ok(None));
    }
}
