use super::{Prepared, locale::Formats, mocks::Mocks, strings, values::reason, viewport::Fonts};
use crate::{Value, files::runtime_trust, scenario::Scenario};
use loom_compiler::libraries::{Function, FunctionKind};
use loom_runtime::{
    display::Rgba,
    environment::{Environment, asks_letters},
    host::{Kind, NamedBinding},
    session::Input,
};
use std::{collections::HashMap, sync::Arc};

pub(super) struct Called<'a>(Vec<(&'a Function, Option<usize>)>);

impl<'a> Called<'a> {
    pub(super) fn new(
        p: &'a Prepared<'_>,
        scenario: &'a Scenario,
        values: &mut Vec<&'a Value>,
        runs_clocks: bool,
        simulates: bool,
    ) -> Self {
        let mut functions = Vec::new();
        for f in p.compiled.functions.iter().flat_map(|name| {
            p.registry
                .function(name)
                .filter(|f| f.kind != FunctionKind::Async)
                .into_iter()
                .chain(p.registry.function_of_kind(name, FunctionKind::Async))
        }) {
            let name = f.name.as_str();
            let script = scenario.libraries.get(name);
            let source = simulates && f.kind == FunctionKind::Source;
            if runs_clocks && script.is_none() && matches!(name, "time.tick" | "time.now" | "time.frame") {
                continue;
            }
            let result = if f.kind != FunctionKind::Pure && !source {
                None
            } else if let Some(v) = script {
                values.push(v);
                Some(values.len() - 1)
            } else if source || name == "time.media" {
                None
            } else if p.host_functions.is_some() && matches!(p.fonts, Fonts::Host(_)) && asks_letters(name) {
                None
            } else if ["format.", "text.", "time.", "motion."].iter().any(|library| name.starts_with(library)) {
                continue;
            } else if p.host_functions.is_some() {
                None
            } else {
                values.push(&Value::Null);
                Some(values.len() - 1)
            };
            functions.push((f, result));
        }
        Self(functions)
    }

    pub(super) fn scripts<'i>(&self, inputs: &'i [Input<'i>]) -> impl Iterator<Item = (&'a str, Input<'i>)> {
        self.0.iter().filter_map(|&(f, at)| Some((f.name.as_ref(), inputs[at?])))
    }

    pub(super) fn bindings(&self) -> Vec<NamedBinding<'a, 'static>> {
        let binding = |&(f, _): &(&'a Function, Option<usize>)| NamedBinding {
            name: f.name.as_ref(),
            kind: match f.kind {
                FunctionKind::Action => Kind::Action,
                FunctionKind::Pure => Kind::Pure,
                FunctionKind::Source => Kind::Source,
                FunctionKind::Async => Kind::Async,
            },
            access: runtime_trust(f.access),
            min_arguments: *f.arity().start() as u8,
            max_arguments: *f.arity().end() as u8,
            replies: &[],
        };
        self.0.iter().map(binding).collect()
    }
}

pub(super) fn environment<'a>(
    p: &'a Prepared<'_>,
    strings: &[(&'a str, &'a str)],
    counted: Option<&Arc<HashMap<String, String>>>,
    mocks: &'a Mocks<'a>,
    symbols: Option<&'a (dyn Fn(&str) -> bool + Sync)>,
    palette: Option<&[(String, Rgba)]>,
) -> Result<Environment<'a>, String> {
    let environment = Environment::new(strings, &[]).map_err(reason)?;
    let environment = strings::translated(environment, counted, &p.translations)
        .with_millisecond_clock()
        .with_pure_host(mocks)
        .with_fact_host(&Formats::OPCODES, Formats::system().as_ref())
        .with_library_host(Formats::system().clone());
    let environment = match &p.system {
        Some(system) => system(environment),
        None => environment,
    };
    let environment = match symbols {
        Some(draws) => environment.with_symbols(draws),
        None => environment,
    };
    match palette {
        Some(colors) => environment.with_palette(colors.iter().map(|(name, rgba)| (name.as_str(), *rgba))).map_err(reason),
        None => Ok(environment),
    }
}
