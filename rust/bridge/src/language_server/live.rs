use loom_compiler::{Record, Value, json, language::Fields};
#[cfg(feature = "language-server")]
use loom_tools::live::{Appearance, LiveChange, LiveRules, Watch, baseline, inputs};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
#[cfg(not(feature = "language-server"))]
#[allow(dead_code)]
#[path = "../../../tools/src/live/paths.rs"]
mod paths;
#[cfg(not(feature = "language-server"))]
#[path = "../../../tools/src/live/rules.rs"]
mod rules;
#[cfg(not(feature = "language-server"))]
use rules::{LiveChange, LiveRules};

#[cfg(not(feature = "language-server"))]
#[path = "../../../tools/src/live/poll.rs"]
mod poll;
#[cfg(not(feature = "language-server"))]
use poll::Watch;
#[cfg(not(feature = "language-server"))]
#[path = "../../../tools/src/live/appearance.rs"]
mod appearance;
#[cfg(not(feature = "language-server"))]
#[path = "../../../tools/src/live/baseline.rs"]
mod baseline;
#[cfg(not(feature = "language-server"))]
#[path = "../../../tools/src/live/inputs.rs"]
mod inputs;
#[cfg(not(feature = "language-server"))]
use appearance::Appearance;
use inputs::{CompilerRequest, Inputs, Pending, Reload};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

#[derive(Default)]
struct Checkout {
    watch: Watch,
    appearance: Appearance,
    inputs: Inputs,
    baselines: baseline::Baselines,
    compiler: CompilerRequest,
    pending: Option<Pending>,
    paths: BTreeMap<String, String>,
    batch: Option<LiveChange>,
    debounce: Duration,
    longest: Duration,
}

pub(crate) fn open(debounce: f64, longest: f64) -> crate::LoomBridgeAnswer {
    crate::keep(
        |_| 0,
        || {
            Some(Mutex::new(Checkout {
                debounce: Duration::try_from_secs_f64(debounce).unwrap_or_default(),
                longest: Duration::try_from_secs_f64(longest).unwrap_or_default(),
                ..Default::default()
            }))
        },
    )
}

fn index_value(index: &BTreeMap<String, String>) -> Value {
    Value::Record(Record::from_pairs(
        index
            .iter()
            .map(|(name, path)| (name.as_str().into(), Value::string(path))),
    ))
}

fn list(strings: impl IntoIterator<Item = String>) -> Value {
    Value::list(strings.into_iter().map(|s| Value::string(&s)).collect())
}

fn edits(current: &mut Appearance, path: Option<&str>) -> Value {
    if !current.refresh(path) {
        return Value::Null;
    }
    let mut result = Record::empty();
    if let Some(colors) = &current.colors {
        let colors = colors.iter().filter_map(|(name, value)| {
            Some((
                name.as_str().into(),
                Value::Int(Appearance::rgba(value)?.into()),
            ))
        });
        result.set("colors", Value::Record(Record::from_pairs(colors)));
    }
    if let Some(fonts) = &current.fonts {
        let fonts = fonts.iter().map(|(name, font)| {
            let mut entry = Record::empty();
            entry.set("size", Value::Double(font.size));
            entry.set("weight", Value::string(&font.weight));
            (name.as_str().into(), Value::Record(entry))
        });
        result.set("fonts", Value::Record(Record::from_pairs(fonts)));
    }
    Value::Record(result)
}

fn response(request: &Value) -> Option<Value> {
    let path = |key| request.string(key).map(str::to_owned);
    let rules = LiveRules {
        theme_path: path("theme"),
        prelude_path: path("prelude"),
        libraries_path: path("libraries"),
        prelude_families_directory: path("families"),
    };
    let action = request.string("action")?;
    let handle = crate::find::<Mutex<Checkout>>(request.integer("watch")?.try_into().ok()?)?;
    let mut guard = handle.lock().unwrap_or_else(PoisonError::into_inner);
    let checkout = &mut *guard;
    let index = || Some(rules.index_sources(Path::new(request.string("root")?)));
    if action == "appearance" {
        return Some(edits(&mut checkout.appearance, rules.theme_path.as_deref()));
    }
    if action == "index" {
        checkout.paths = index()?;
        if matches!(request.field("poll"), Value::Bool(true)) {
            checkout
                .watch
                .configure(&rules, request.string("localization"));
        }
        return Some(index_value(&checkout.paths));
    }
    let names = |key| {
        request
            .field(key)
            .as_list()?
            .iter()
            .map(|item| item.as_str().map(str::to_owned))
            .collect::<Option<BTreeSet<_>>>()
    };
    let flag = |key| matches!(request.field(key), Value::Bool(true));
    if action == "compilations" {
        return Some(Value::Int(
            checkout.inputs.compilations(request.string("id")?) as i64,
        ));
    }
    if matches!(action, "watch" | "poll") {
        let now = Duration::from_nanos(request.integer("now")?.try_into().ok()?);
        let changes = if action == "poll" {
            let mut ids = names("registered")?;
            ids.extend(
                names("observed")?
                    .iter()
                    .filter_map(|id| id.strip_prefix(".source:").map(str::to_owned)),
            );
            checkout.watch.poll(ids.iter().filter_map(|id| {
                Some((
                    checkout.paths.get(id)?.as_str(),
                    checkout.inputs.imports(id),
                ))
            }))
        } else {
            names("changes")?.into_iter().collect()
        };
        let due = checkout.watch.deliver(
            &rules,
            &changes,
            flag("rescan"),
            now,
            checkout.debounce,
            checkout.longest,
        );
        return Some(Value::Int(
            due.map_or(0, |time| time.as_nanos().min(i64::MAX as u128) as i64),
        ));
    }
    let mut result = Record::empty();
    if action == "effects" {
        let (paths, rescan) = checkout.watch.take();
        let change = LiveChange::new(&paths, rescan, &rules);
        result.set("reloadsPrelude", Value::Bool(change.reloads_prelude));
        result.set("reloadsLibraries", Value::Bool(change.reloads_libraries));
        result.set("reloadsAppearance", Value::Bool(change.reloads_appearance));
        result.set("reloadsMocks", Value::Bool(change.reloads_mocks));
        checkout.batch = Some(change);
    } else if action == "plan" {
        let change = checkout.batch.take()?;
        let old = if change.needs_index(&checkout.paths.values().cloned().collect()) {
            let files = index()?;
            result.set("index", index_value(&files));
            Some(std::mem::replace(&mut checkout.paths, files))
        } else {
            None
        };
        let location = |id: &str| {
            checkout
                .paths
                .get(id)
                .or_else(|| old.as_ref()?.get(id))
                .cloned()
        };
        let sources = change.source_ids(location);
        let dependents = checkout
            .inputs
            .importing()
            .filter(|id| location(id).is_some_and(|path| change.touches_imports(&path)))
            .cloned()
            .collect();
        let (compile, retry) = change.recompiles(
            &names("known")?,
            &sources,
            &dependents,
            flag("librariesChanged"),
        );
        let notifications = checkout.inputs.notifications(
            Path::new(request.string("root")?),
            &checkout.paths,
            &change,
            &sources,
            names("observed")?,
        );
        result.set("notifications", list(notifications));
        result.set("compile", list(compile));
        result.set("retry", list(retry));
    } else {
        return None;
    }
    Some(Value::Record(result))
}

pub(super) fn call(request: &Value) -> Result<String, String> {
    if request.string("action") == Some("root") {
        return Ok(inputs::root_path(Path::new(
            request.string("root").ok_or("missing root")?,
        )));
    }
    let mut text = String::new();
    json::write_value(&response(request).ok_or("invalid live request")?, &mut text);
    Ok(text)
}

pub(super) fn input(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut parts = bytes.splitn(2, |&b| b == 0);
    let request = json::read(parts.next()?, 4096 + 32, 2, true)?;
    let payload = parts.next().unwrap_or_default();
    let action = request.string("action")?;
    let path = |key| request.string(key).map(Path::new);
    if action == "source" {
        return inputs::read_source(path("root")?, path("path")?);
    }
    let handle = crate::find::<Mutex<Checkout>>(request.integer("watch")?.try_into().ok()?)?;
    let mut guard = handle.lock().unwrap_or_else(PoisonError::into_inner);
    let checkout = &mut *guard;
    let flag = |key| matches!(request.field(key), Value::Bool(true));
    match action {
        "declarations" => {
            let n = request.integer("length")?.try_into().ok()?;
            let (libraries, bundled) = payload.split_at_checked(n)?;
            checkout.compiler.declarations(libraries, bundled)?;
        }
        "compile" => return checkout.compiler.start(checkout.pending.as_ref()?),
        "include" => {
            return CompilerRequest::module(
                request.string("path")?,
                request.string("importer")?,
                request.string("id")?,
                payload,
            );
        }
        "prelude" => {
            checkout.inputs.prelude = if flag("bundled") {
                None
            } else {
                Some(std::str::from_utf8(payload).ok()?.into())
            };
        }
        "prepare" => {
            let id = request.string("id")?;
            let reload = checkout.inputs.prepare(
                path("root")?,
                id,
                checkout.paths.get(id).map(Path::new),
                path("bundled"),
                request.integer("revision")?.try_into().ok()?,
                flag("retry"),
            );
            match reload {
                Reload::Keep => return Some(Vec::new()),
                Reload::Revert => return Some(vec![1]),
                Reload::Prepare(mut pending) => {
                    let mut response = vec![if pending.check_bundle.is_some() { 3 } else { 2 }];
                    let custom = flag("checkout");
                    if custom && pending.check_bundle.is_none() {
                        response.push(0);
                    } else {
                        response.extend_from_slice(pending.source_id().as_bytes());
                        response.push(0);
                        response.extend_from_slice(pending.source.as_bytes());
                    }
                    if !custom {
                        pending.source = String::new();
                    }
                    checkout.pending = Some(pending);
                    return Some(response);
                }
            }
        }
        "module" => {
            checkout
                .pending
                .as_mut()?
                .modules()
                .insert(request.string("path")?.to_owned(), payload.to_vec());
        }
        "bundle" => {
            let mut pending = checkout.pending.take()?;
            if flag("loaded") && pending.matches_bundle() {
                checkout.inputs.finish(pending, false, false);
                return Some(vec![1]);
            }
            checkout.inputs.compile(&mut pending);
            checkout.pending = Some(pending);
            return Some(vec![0]);
        }
        "finish" => {
            if let Some(bundled) = path("bundled") {
                let names = request.field("state").as_list()?.iter().filter_map(Value::as_str);
                if let Some(message) = checkout.baselines.problem(request.string("id")?, bundled, names, flag("sensitive")) {
                    return Some(message.into_bytes());
                }
            }
            checkout
                .inputs
                .finish(checkout.pending.take()?, flag("failed"), flag("transient"));
        }
        _ => return None,
    }
    Some(Vec::new())
}
