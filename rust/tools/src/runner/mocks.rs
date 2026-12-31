use super::{
    values::export,
    viewport::{Fallback, rows},
};
use crate::{Value, json, protocol::encode};
use loom_runtime::{
    host::{PureHost, SourceHost, TextFacts, TextQueries, TextQuery},
    layout::page::ImageDimensions,
    model::Value as Runtime,
    session::Input,
    values::{Error, Result, Values},
};
use std::{
    collections::BTreeMap,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

use super::deliveries::Script;
use crate::check::HostFunctions;

/// Libraries the runtime answers itself unless a scenario mocks them.
const SYSTEM: [&str; 4] = ["format.", "text.", "time.", "image.size"];

fn answer(v: Input<'_>) -> Option<Input<'_>> {
    v.get("value").or_else(|| v.envelope().whole.then_some(v))
}

#[derive(Default)]
struct Trace {
    calls: Vec<(String, String)>,
    cursors: BTreeMap<String, usize>,
    failure: Option<String>,
    bytes: usize,
}
pub(super) struct Mocks<'a> {
    scripts: BTreeMap<&'a str, Input<'a>>,
    letters: Option<Fallback>,
    queries: Option<TextQueries>,
    dimensions: Option<ImageDimensions>,
    dark: bool,
    functions: Option<&'a HostFunctions>,
    trace: Mutex<Trace>,
    playing: AtomicBool,
    is_live: bool,
}
impl<'a> Mocks<'a> {
    pub(super) fn new(
        scripts: impl Iterator<Item = (&'a str, Input<'a>)>,
        letters: Option<Fallback>,
        queries: Option<TextQueries>,
        dimensions: Option<ImageDimensions>,
        dark: bool,
        functions: Option<&'a HostFunctions>,
    ) -> Self {
        Self {
            scripts: scripts.collect(),
            letters,
            queries,
            dimensions,
            dark,
            functions,
            trace: Mutex::default(),
            playing: AtomicBool::new(false),
            is_live: false,
        }
    }
    pub(super) fn live(self) -> Self {
        Self { is_live: true, ..self }
    }
    pub(super) fn start(&self) {
        self.playing.store(true, Ordering::Relaxed)
    }
    fn script(&self, name: &str, args: &[Value], trace: &mut Trace) -> Option<Input<'a>> {
        let script = self.scripts.get(name).copied()?;
        if let Some(sequence) = script.get("sequence") {
            let cursor = trace.cursors.entry(name.to_owned()).or_default();
            let items = match sequence {
                Input::List(items) => items,
                _ => &[],
            };
            let entry = super::deliveries::select(cursor, items.len(), false).and_then(|i| items.get(i));
            if entry.is_none() {
                let message = format!("{name}: mock responses exhausted at call {}", *cursor + 1);
                trace.failure.get_or_insert(message);
            }
            entry.copied()
        } else if let Some(table @ Input::Record(_)) = script.get("byArgument") {
            table.get(&args.first().map(Value::text).unwrap_or_default())
        } else {
            Some(script)
        }
    }
    pub(super) fn take(
        &self,
        calls: &mut Vec<(String, Vec<Value>)>,
    ) -> std::result::Result<(), String> {
        let mut trace = self.trace.lock().map_err(|_| "mock trace unavailable")?;
        if let Some(err) = trace.failure.take() {
            return Err(err);
        }
        for (name, args) in trace.calls.drain(..) {
            let Some(Value::List(args)) = json::read(args.as_bytes(), 1 << 20, 66, false) else {
                return Err("invalid mock arguments".into());
            };
            calls.push((name, std::rc::Rc::unwrap_or_clone(args)));
        }
        Ok(())
    }
}
impl PureHost for Mocks<'_> {
    fn image_size(&self, name: &str) -> Option<[f64; 2]> {
        self.dimensions?(name, self.dark)
    }

    fn text_size(&self, text: &str, max_width: f64, line_limit: i64) -> Option<([f64; 2], i64)> {
        let (size, lines) = self.letters?.size(text, max_width, line_limit);
        Some(([size.width, size.height], lines as i64))
    }

    fn text_rows(&self, text: &str, max_width: f64) -> Option<Vec<usize>> {
        self.letters?;
        Some(rows(text, max_width).map(|(end, _)| end).collect())
    }

    fn text_facts(&self, query: &TextQuery<'_>) -> Option<TextFacts> {
        self.queries?(query)
    }

    fn observe_call(&self, name: &str, values: Values<'_>, args: &[Runtime]) -> Result<()> {
        if self.is_live {
            return Ok(());
        }
        let args = args
            .iter()
            .map(|&v| export(values, v).map_err(|_| Error::InvalidReference))
            .collect::<Result<Vec<_>>>()?;
        let encoded = encode(&Value::list(args));
        let mut trace = self.trace.lock().map_err(|_| Error::InvalidReference)?;
        trace.bytes += name.len() + encoded.len() + 48;
        if trace.bytes > 16 << 20 {
            return Err(Error::Limit("mock calls"));
        }
        trace.calls.push((name.to_owned(), encoded));
        Ok(())
    }

    fn packet(&self, name: &str, values: Values<'_>, args: &[Runtime]) -> Result<Option<Vec<u8>>> {
        let Some(functions) = self.functions else { return Ok(None) };
        // Without letters of the runner's own, a text is measured by the host that draws it.
        let measures = self.letters.is_none() && loom_runtime::environment::asks_letters(name);
        if self.scripts.contains_key(name) || (!measures && SYSTEM.iter().any(|library| name.starts_with(library))) {
            return Ok(None);
        }
        let args = args
            .iter()
            .map(|&v| export(values, v).map_err(|_| Error::InvalidReference))
            .collect::<Result<Vec<_>>>()?;
        Ok(functions(name, &args))
    }

    fn reply(&self, name: &str, values: Values<'_>, args: &[Runtime]) -> Result<Option<Input<'_>>> {
        if name == "time.media" && !self.scripts.contains_key(name) {
            static ORIGIN: OnceLock<Instant> = OnceLock::new();
            let media = ORIGIN.get_or_init(Instant::now).elapsed().as_secs_f64();
            return Ok(Some(Input::Double(media)));
        }
        if SYSTEM.iter().any(|library| name.starts_with(library)) && !self.scripts.contains_key(name)
        {
            return Ok(None);
        }
        if self.is_live && name.starts_with("audio.") && !self.scripts.contains_key(name) {
            return Ok(None);
        }
        let args = args
            .iter()
            .map(|&v| export(values, v).map_err(|_| Error::InvalidReference))
            .collect::<Result<Vec<_>>>()?;
        let mut trace = self.trace.lock().map_err(|_| Error::InvalidReference)?;
        let v = self.script(name, &args, &mut trace).unwrap_or(Input::Null);
        Ok(Some(answer(v).unwrap_or(Input::Null)))
    }
}
impl SourceHost for Mocks<'_> {
    fn initial(
        &self,
        name: &str,
        values: Values<'_>,
        args: &[Runtime],
    ) -> Result<Option<Input<'_>>> {
        if !self.playing.load(Ordering::Relaxed) {
            return Ok(None);
        }
        let args = args
            .iter()
            .map(|&v| export(values, v).map_err(|_| Error::InvalidReference))
            .collect::<Result<Vec<_>>>()?;
        let mut trace = self.trace.lock().map_err(|_| Error::InvalidReference)?;
        let script = self.script(name, &args, &mut trace);
        Ok(script.and_then(answer))
    }
}
