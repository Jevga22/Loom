use std::collections::BTreeMap;

pub const LIMIT: usize = 10_000;
pub const EXCEEDED: &str = "mock delivery limit exceeded: more than 10000 replies and timer firings in one advance; advance in smaller steps or slow the every(…) timer";

pub fn select(cursor: &mut usize, count: usize, repeat: bool) -> Option<usize> {
    if *cursor >= count {
        return repeat.then(|| count.checked_sub(1)).flatten();
    }
    let selected = *cursor;
    *cursor += 1;
    Some(selected)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Envelope {
    pub whole: bool,
    pub immediate: bool,
    pub delayed: bool,
}

pub fn envelope(value: bool, reply: bool, replies: bool, publish: bool, error: bool) -> Envelope {
    let whole = !(value || reply || replies || publish);
    Envelope {
        whole,
        immediate: whole || value,
        delayed: !whole || error,
    }
}

#[derive(Default, Debug, Clone, Copy)]
pub struct Message {
    pub millis: f64,
    pub valid: bool,
    pub event: bool,
    pub bad_delay: bool,
}

pub fn message(handler: &str, publication: bool, value: bool, millis: f64) -> Message {
    let complete = if publication {
        value
    } else {
        !handler.is_empty()
    };
    let bad_delay = (publication || complete) && delay(millis).is_none();
    Message {
        millis,
        valid: complete && !bad_delay,
        event: !publication && handler == "$event",
        bad_delay,
    }
}

pub trait Script<'a>: Sized + Copy {
    fn get(self, key: &str) -> Option<Self>;
    fn number(self) -> Option<f64>;
    fn handler_name(self) -> Option<&'a str>;

    fn envelope(self) -> Envelope {
        envelope(
            self.get("value").is_some(),
            self.get("reply").is_some(),
            self.get("replies").is_some(),
            self.get("publish").is_some(),
            self.get("error").is_some(),
        )
    }

    fn millis(self, tolerant: bool) -> f64 {
        self.get("delayMs").map_or(0., |value| {
            value
                .number()
                .unwrap_or(if tolerant { 0. } else { f64::NAN })
        })
    }

    fn reply(self, publication: bool, tolerant: bool) -> Delivery<'a> {
        let handler = self
            .get("handler")
            .and_then(Self::handler_name)
            .unwrap_or_default();
        let value = self.get("value").is_some();
        let plan = message(handler, publication, value, self.millis(tolerant));
        Delivery {
            handler: if plan.event { None } else { Some(handler) },
            delay: plan.millis,
            bad_delay: plan.bad_delay,
            error: if plan.valid {
                None
            } else if publication {
                Some("publication requires a value and a valid delay")
            } else {
                Some("reply requires a handler and a valid delay")
            },
        }
    }
}

pub struct Delivery<'a> {
    pub handler: Option<&'a str>,
    pub delay: f64,
    pub error: Option<&'static str>,
    pub bad_delay: bool,
}

impl Delivery<'_> {
    pub fn first_error(&self) -> Option<&'static str> {
        if self.bad_delay {
            Some("delayMs is out of range")
        } else {
            self.error
        }
    }
}

impl<'a> Script<'a> for &'a loom_compiler::Value {
    fn get(self, key: &str) -> Option<Self> {
        self.as_record()?.get(key)
    }
    fn number(self) -> Option<f64> {
        self.as_double()
    }
    fn handler_name(self) -> Option<&'a str> {
        self.as_str()
    }
}

use loom_compiler::{Record, Value};
use loom_runtime::session::Input;

impl<'a> Script<'a> for Input<'a> {
    fn get(self, key: &str) -> Option<Self> {
        let Input::Record(items) = self else {
            return None;
        };
        items.iter().find_map(|(k, v)| (*k == key).then_some(*v))
    }
    fn number(self) -> Option<f64> {
        match self {
            Input::Bool(b) => Some(if b { 1. } else { 0. }),
            Input::Double(d) => Some(d),
            Input::Int(i) => Some(i as f64),
            Input::Text(s) => loom_runtime::number::parse_double(s),
            _ => None,
        }
    }
    fn handler_name(self) -> Option<&'a str> {
        if let Input::Text(s) = self {
            Some(s)
        } else {
            None
        }
    }
}

fn records(input: Option<Input<'_>>) -> &[Input<'_>] {
    if let Some(Input::List(items)) = input {
        items
    } else {
        &[]
    }
}

fn response(script: Input<'_>, live: bool) -> Value {
    let form = script.envelope();
    let mut result = Record::empty();
    result.set("whole", Value::Bool(form.whole));
    let wait = if form.delayed {
        script.millis(live)
    } else {
        0.
    };
    if let Some(millis) = delay(wait) {
        result.set("delay", Value::Double(millis));
    }
    for key in ["replies", "publish"] {
        let publication = key == "publish";
        let one = script
            .get("reply")
            .filter(|_| !publication)
            .map(|entry| (-1, entry));
        let many = records(script.get(key))
            .iter()
            .enumerate()
            .map(|(i, entry)| (i as i64, *entry));
        let mut messages = Vec::new();
        for (index, item) in one.into_iter().chain(many) {
            if !matches!(item, Input::Record(_)) {
                continue;
            }
            let plan = item.reply(publication, live);
            let mut message = Record::empty();
            if let Some(issue) = plan.error {
                if live {
                    continue;
                }
                if plan.bad_delay && (!publication || item.get("value").is_some()) {
                    message.set("badDelay", Value::Bool(true));
                }
                message.set("issue", Value::string(issue));
            } else {
                message.set("delay", Value::Double(plan.delay));
                if let Some(handler) = plan.handler {
                    message.set("handler", Value::string(handler));
                }
            }
            message.set("index", Value::Int(index));
            messages.push(Value::Record(message));
        }
        result.set(key, Value::list(messages));
    }
    Value::Record(result)
}

pub fn bind_script(script: Input<'_>, live: bool) -> Value {
    let mut result = Record::empty();
    if let Some(sequence) = script.get("sequence") {
        result.set(
            "sequence",
            Value::list(
                records(Some(sequence))
                    .iter()
                    .map(|v| response(*v, live))
                    .collect(),
            ),
        );
    } else if !live && let Some(Input::Record(table)) = script.get("byArgument") {
        result.set(
            "table",
            Value::Record(Record::from_pairs(
                table
                    .iter()
                    .map(|(key, v)| ((*key).into(), response(*v, live))),
            )),
        );
    } else {
        result.set("single", response(script, live));
    }
    Value::Record(result)
}

pub fn sleep(millis: f64) -> f64 {
    if millis.is_finite() && millis > 0. {
        millis.min(3_600_000.)
    } else {
        0.
    }
}

pub fn delay(millis: f64) -> Option<f64> {
    (0.0..=3_600_000.).contains(&millis).then_some(millis)
}

pub fn end(time: f64, millis: f64) -> Result<f64, &'static str> {
    if delay(millis).is_none() {
        return Err("advance requires milliseconds between 0 and 3600000");
    }
    Ok(time + millis)
}

pub struct Queue<T> {
    entries: BTreeMap<(u64, u64, u64), T>,
    sequence: u64,
}

impl<T> Default for Queue<T> {
    fn default() -> Self {
        Self {
            entries: BTreeMap::new(),
            sequence: 0,
        }
    }
}

impl<T> Queue<T> {
    pub fn push(&mut self, due: f64, order: u64, value: T) -> u64 {
        self.sequence += 1;
        self.entries
            .insert((due.max(0.).to_bits(), order, self.sequence), value);
        self.sequence
    }
    pub fn due(&self, end: f64) -> Option<(f64, u64)> {
        let (&(due, order, _), _) = self.entries.first_key_value()?;
        let time = f64::from_bits(due);
        (time <= end).then_some((time, order))
    }
    pub fn pop(&mut self) -> Option<(u64, T)> {
        self.entries
            .pop_first()
            .map(|((_, _, id), value)| (id, value))
    }
    pub fn retain(&mut self, keep: impl Fn(&T) -> bool) {
        self.entries.retain(|_, value| keep(value))
    }
    pub fn drain(&mut self) -> Vec<(u64, f64)> {
        let mut times = std::mem::take(&mut self.entries)
            .into_keys()
            .map(|(time, _, id)| (id, f64::from_bits(time)))
            .collect::<Vec<_>>();
        times.sort_unstable_by_key(|(id, _)| std::cmp::Reverse(*id));
        times
    }
    pub fn cancel(&mut self, id: u64) {
        self.entries.retain(|key, _| key.2 != id)
    }
    pub fn count(&self) -> usize {
        self.entries.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelopes_distinguish_missing_values_from_explicit_nulls() {
        let plain = envelope(false, false, false, false, false);
        assert!(plain.whole && plain.immediate && !plain.delayed);
        let failure = envelope(false, false, false, false, true);
        assert!(failure.whole && failure.immediate && failure.delayed);
        let published = envelope(false, false, false, true, false);
        assert!(!published.whole && !published.immediate && published.delayed);
        assert_eq!(published, envelope(false, true, false, false, false));
        assert_eq!(published, envelope(false, false, true, false, false));
        let explicit = envelope(true, false, false, true, false);
        assert!(!explicit.whole && explicit.immediate && explicit.delayed);
        for millis in [f64::NAN, f64::INFINITY, -1., 0.] {
            assert_eq!(sleep(millis), 0.);
        }
        assert_eq!(sleep(3.25), 3.25);
        assert_eq!(sleep(4e6), 3.6e6);
    }

    #[test]
    fn strict_and_live_sequences() {
        let mut at = 0;
        assert_eq!(select(&mut at, 0, true), None);
        assert_eq!(select(&mut at, 2, false), Some(0));
        assert_eq!(select(&mut at, 2, false), Some(1));
        assert_eq!(select(&mut at, 2, false), None);
        assert_eq!(select(&mut at, 2, true), Some(1));
        assert_eq!(select(&mut at, 2, true), Some(1));
        assert_eq!(at, 2);
    }

    #[test]
    fn equal_deadlines_follow_clock_order_then_insertion() {
        let mut queue = Queue::default();
        queue.push(40., 3, "d");
        queue.push(40., 1, "b");
        let cancel = queue.push(10., 3, "never");
        queue.push(30., 7, "a");
        queue.push(40., 1, "c");
        queue.cancel(cancel);
        assert_eq!(queue.due(29.), None);
        assert_eq!(queue.due(30.), Some((30., 7)));
        for expected in ["a", "b", "c", "d"] {
            assert_eq!(queue.pop().unwrap().1, expected);
        }
        assert_eq!(queue.due(40.), None);
        let a = queue.push(20., 0, "a");
        let b = queue.push(5., 0, "b");
        let mut live = queue.drain();
        assert_eq!(live.pop(), Some((a, 20.)));
        assert_eq!(live.pop(), Some((b, 5.)));
        assert_eq!(queue.count(), 0);
        assert!(end(1., f64::NAN).is_err());
        assert!(end(1., 3_600_001.).is_err());
    }
}

#[cfg(test)]
mod message_tests {
    use super::*;

    #[test]
    fn invalid_payload_precedes_delay_and_only_replies_expand_events() {
        let absent = message("", false, false, f64::NAN);
        assert!(!absent.valid && !absent.bad_delay);
        assert!(message("reply", false, false, -1.).bad_delay);
        assert!(!message("unused", true, false, 0.).valid);
        assert!(message("", true, false, -1.).bad_delay);
        let source = message("$event", true, true, 3_600_000.);
        assert!(source.valid && !source.event);
        let reply = message("$event", false, false, 50.);
        assert!(reply.valid && reply.event);
        assert_eq!(reply.millis, 50.);
    }
}

#[cfg(test)]
mod binding_tests {
    use loom_compiler::language::Fields;
    use super::*;

    #[test]
    fn sequence_and_argument_tables_select_the_script_before_planning() {
        let fields = [("value", Input::Int(9)), ("delayMs", Input::Int(40))];
        let script = Input::Record(&fields);
        let table = [("x", script)];
        let arguments = [("byArgument", Input::Record(&table))];
        let strict = bind_script(Input::Record(&arguments), false);
        assert_eq!(strict.field("table").field("x").field("delay").as_double(), Some(40.));
        let live = bind_script(Input::Record(&arguments), true);
        assert_eq!(live.field("single").field("whole"), &Value::Bool(true));
        let items = [script, Input::Int(2)];
        let sequence = [arguments[0], ("sequence", Input::List(&items))];
        let compiled = bind_script(Input::Record(&sequence), false);
        assert_eq!(compiled.field("sequence").as_list().unwrap().len(), 2);
        assert!(!compiled.contains("table"));
    }

    #[test]
    fn preserve_invalid_publication_precedence_and_live_delay_fallback() {
        let fields = [("delayMs", Input::Text("later")), ("value", Input::Int(4))];
        let incomplete = Input::Record(&fields[..1]);
        let complete = Input::Record(&fields);
        assert_eq!(incomplete.reply(true, false).first_error(), Some("delayMs is out of range"));
        let items = [incomplete, complete];
        let entries = [("publish", Input::List(&items))];
        let script = Input::Record(&entries);
        let strict = response(script, false);
        let messages = strict.field("publish").as_list().unwrap();
        assert!(!messages[0].contains("badDelay"));
        assert!(messages[1].contains("badDelay"));
        assert!(messages.iter().all(|m| m.contains("issue")));
        let live = response(script, true);
        let messages = live.field("publish").as_list().unwrap();
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].field("index"), &Value::Int(1));
        assert_eq!(messages[0].field("delay").as_double(), Some(0.));
    }
}
