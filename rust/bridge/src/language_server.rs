#![forbid(unsafe_code)]

#[cfg(not(feature = "language-server"))]
pub(crate) fn run(_: u64, _: &[u8], _: &mut [u8]) -> bool {
    eprintln!("The CLI needs loom-bridge built with the language-server feature.");
    false
}

#[cfg(feature = "language-server")]
pub(crate) fn run(_: u64, launch: &[u8], output: &mut [u8]) -> bool {
    let (Some(launch), [code]) = (loom_tools::lsp::launch::Launch::read(launch), output) else {
        return false;
    };
    *code = launch.run_command();
    true
}

#[cfg(not(feature = "language-server"))]
#[path = "../../tools/src/scenario.rs"]
#[allow(dead_code)]
mod scenario;

#[cfg(feature = "language-server")]
use loom_tools::scenario;

#[cfg(not(feature = "language-server"))]
#[path = "../../tools/src/budget/limits.rs"]
mod budget;
mod budgets;
pub(crate) mod clock;
#[cfg(not(feature = "language-server"))]
#[path = "../../tools/src/runner/deliveries.rs"]
mod deliveries;
mod scenarios;
#[cfg(feature = "language-server")]
use loom_tools::budget;
#[cfg(feature = "language-server")]
use loom_tools::runner::deliveries;

#[cfg(not(feature = "language-server"))]
#[path = "../../tools/src/find/matching.rs"]
mod matching;
#[cfg(feature = "language-server")]
use loom_tools::find as matching;

fn table(
    request: &loom_compiler::Value,
) -> Result<std::collections::HashMap<String, String>, String> {
    use loom_compiler::language::Fields;
    request
        .field("strings")
        .as_record()
        .ok_or("missing strings")?
        .iter()
        .map(|(k, v)| {
            Ok((
                k.to_string(),
                v.as_str().ok_or("invalid localized string")?.to_string(),
            ))
        })
        .collect()
}

fn matches(request: &loom_compiler::Value) -> Result<String, String> {
    use loom_compiler::{Value, json, language::Fields};
    let limit = request.integer("limit").unwrap_or(15).max(0) as usize;
    let query = request.string("query").ok_or("missing query")?;
    let strings = table(request)?;
    let rows = matching::matching(query, &strings, limit)
        .into_iter()
        .map(|(key, value)| Value::list(vec![Value::string(key), Value::string(value)]))
        .collect();
    let mut text = String::new();
    json::write_value(&Value::list(rows), &mut text);
    Ok(text)
}

#[cfg(not(feature = "language-server"))]
#[path = "../../tools/src/runner/steps.rs"]
mod steps;
#[cfg(feature = "language-server")]
use loom_tools::runner::steps;
mod edits;
mod fixtures;

#[cfg(not(feature = "language-server"))]
#[path = "../../tools/src/runner/contract_rules.rs"]
mod contract_rules;
#[cfg(feature = "language-server")]
use loom_tools::runner::contract_rules;
mod contracts;

#[cfg(not(feature = "language-server"))]
#[allow(dead_code)]
#[path = "../../tools/src/check/discovery.rs"]
mod discovery;
#[cfg(feature = "language-server")]
use loom_tools::check::discovery;

fn paths(files: Vec<std::path::PathBuf>) -> String {
    use loom_compiler::Value;
    let values = files
        .into_iter()
        .map(|p| Value::string(&p.to_string_lossy()))
        .collect();
    let mut text = String::new();
    loom_compiler::json::write_value(&Value::list(values), &mut text);
    text
}

pub(crate) fn request(kind: u64, input: &[u8]) -> crate::LoomBridgeAnswer {
    crate::bytes(|| {
        let result = if kind == 1 {
            use loom_compiler::language::Fields;
            let request = loom_compiler::json::read(input, 2_000_032, 12, true)?;
            match request.string("operation")? {
                "profile" => scenarios::profile(&request),
                "step" => fixtures::call(&request),
                "contracts" => contracts::call(&request),
                _ => return None,
            }
        } else {
            std::thread::scope(|scope| {
                std::thread::Builder::new()
                    .stack_size(16 << 20)
                    .spawn_scoped(scope, move || {
                        use loom_compiler::language::Fields;
                        let request = loom_compiler::json::read(input, 2_000_032, 52, true)?;
                        if request.string("operation") == Some("edits") {
                            return Some(edits::call(&request));
                        }
                        if request.string("operation") == Some("testFiles") {
                            let path = std::path::Path::new(request.string("path")?);
                            return Some(discovery::test_files(path, path).map(paths));
                        }
                        if request.string("operation") == Some("budget") {
                            return Some(budgets::call(&request));
                        }
                        if request.string("operation") == Some("scenario") {
                            return Some(scenarios::call(&request));
                        }
                        if request.string("operation") == Some("matches") {
                            return Some(matches(&request));
                        }
                        #[cfg(feature = "language-server")]
                        return Some(hosted::call(&request, input));
                        #[cfg(not(feature = "language-server"))]
                        None
                    })
                    .ok()?
                    .join()
                    .ok()?
            })?
        };
        let (status, body) = match result {
            Ok(body) => (0, body),
            Err(message) => (1, message),
        };
        let mut reply = Vec::with_capacity(body.len() + 1);
        reply.push(status);
        reply.extend_from_slice(body.as_bytes());
        Some(reply)
    })
}

#[cfg(feature = "language-server")]
mod hosted {
    use loom_compiler::{
        Prelude, Value, command,
        libraries::{Libraries, Library},
    };
    use loom_tools::{
        check::Environment,
        protocol::{Fields, encode, object},
        scaffold,
    };
    use std::path::Path;

    fn field<'a>(request: &'a Value, key: &str) -> Result<&'a str, String> {
        request.string(key).ok_or_else(|| format!("missing {key}"))
    }

    fn words(request: &Value, key: &str) -> Result<Vec<String>, String> {
        request
            .field(key)
            .as_list()
            .ok_or_else(|| format!("missing {key}"))?
            .iter()
            .map(|v| {
                v.as_str()
                    .map(String::from)
                    .ok_or_else(|| format!("invalid {key}"))
            })
            .collect()
    }

    fn environment(request: &Value) -> Result<Environment, String> {
        let mut env = Environment::default();
        if let Some(libraries) = request.field("libraries").as_list() {
            env.libraries = Libraries::default();
            for raw in libraries {
                env.libraries.declare(Library::from_json(&encode(raw))?);
            }
        }
        if let Some(modules) = request.field("modules").as_record() {
            for (id, text) in modules.iter() {
                env.modules.insert(
                    id.to_string(),
                    text.as_str().ok_or("invalid module")?.to_owned(),
                );
            }
        }
        if let Some(source) = request.string("prelude") {
            env.prelude = Some(Prelude::parse(source).map_err(|e| e.to_string())?);
        }
        env.trust = match request.string("trust").unwrap_or("app") {
            "app" => loom_compiler::Trust::App,
            "user" => loom_compiler::Trust::User,
            "untrusted" => loom_compiler::Trust::Untrusted,
            _ => return Err("invalid trust".into()),
        };
        if request.contains("strings") {
            env.strings.extend(super::table(request)?);
        }
        if let Some(directory) = request.string("themes") {
            env.themes = loom_tools::theme_export::themes(Path::new(directory)).into();
        }
        Ok(env)
    }

    pub(super) fn call(request: &Value, input: &[u8]) -> Result<String, String> {
        let directory = || field(request, "directory").map(Path::new);
        match field(request, "operation")? {
            "graph" => {
                let report = loom_tools::runner::graph::hosted(
                    field(request, "query")?,
                    directory()?,
                    &words(request, "contracts")?,
                    request.integer("limit").unwrap_or(80),
                    request.integer("offset").unwrap_or(0),
                    || {
                        let request = loom_compiler::json::read(input, 2_000_032, 52, true)
                            .ok_or("invalid graph environment")?;
                        environment(&request)
                    },
                )?;
                Ok(encode(&report))
            }
            "checkFiles" => {
                let folder = directory()?;
                if let Some(root) = request.string("repository") {
                    let mut files = Vec::new();
                    for screen in loom_tools::files::screens(Path::new(root), true).into_values() {
                        files.extend(super::discovery::input_files(&screen)?);
                    }
                    if files.is_empty() {
                        return Err(format!("no Loom screens in {root}"));
                    }
                    files.sort_by(|a, b| a.as_os_str().cmp(b.as_os_str()));
                    return Ok(super::paths(files));
                }
                if !folder.exists() {
                    return Err(format!("no Loom sources in {}", folder.display()));
                }
                super::discovery::input_files(folder).map(super::paths)
            }
            "benchTargets" => {
                let folder = directory()?;
                let root = request.string("root").map(Path::new);
                let words = words(request, "targets")?;
                let arguments = words.iter().map(String::as_str).collect::<Vec<_>>();
                let mut screens = None;
                let (runs, targets) = loom_tools::runner::bench::targets(
                    &arguments,
                    request.string("runs"),
                    |name| {
                        let path = folder.join(name);
                        if path.exists() {
                            return Some(path);
                        }
                        let root = root?;
                        screens
                            .get_or_insert_with(|| loom_tools::files::screens(root, true))
                            .get(name)
                            .cloned()
                    },
                )?;
                let targets = targets
                    .into_iter()
                    .map(|(path, scenario)| {
                        object([
                            ("file", Value::string(&path.to_string_lossy())),
                            (
                                "scenario",
                                scenario.map(Value::string).unwrap_or(Value::Null),
                            ),
                        ])
                    })
                    .collect();
                Ok(encode(&object([
                    ("runs", Value::Int(runs)),
                    ("screens", Value::list(targets)),
                ])))
            }
            "arguments" => {
                use loom_tools::arguments::Arguments;
                let args = words(request, "arguments")?;
                let command = field(request, "command")?;
                let program = field(request, "program")?;
                let flags = words(request, "flags")?;
                let switches: Vec<_> = flags.iter().map(String::as_str).collect();
                let (parsed, usage) = if request.contains("allowed") {
                    let allowed = words(request, "allowed")?;
                    let parsed = Arguments::parse(
                        command,
                        &args,
                        &allowed.iter().map(String::as_str).collect::<Vec<_>>(),
                        &switches,
                    )
                    .map_err(|e| e.replacen(" for loomc ", &format!(" for {program} "), 1))?;
                    (parsed, false)
                } else {
                    Arguments::for_host(
                        command,
                        &args,
                        program,
                        &switches,
                        request.field("usage").is_truthy(),
                    )?
                };
                let list =
                    |items: Vec<&str>| Value::list(items.into_iter().map(Value::string).collect());
                let values = loom_compiler::Record::from_pairs(
                    parsed
                        .values
                        .into_iter()
                        .map(|(key, value)| (key.into(), Value::string(value))),
                );
                Ok(encode(&object([
                    ("positionals", list(parsed.words)),
                    ("values", Value::Record(values)),
                    ("libraries", list(parsed.libraries)),
                    ("flags", list(parsed.flags.into_iter().collect())),
                    ("wantsJSON", Value::Bool(parsed.json)),
                    ("usage", Value::Bool(usage)),
                ])))
            }
            "find" => {
                let paths = words(request, "sources")?;
                let (text, _) = loom_tools::find::find(
                    directory()?,
                    field(request, "query")?,
                    &super::table(request)?,
                    &paths.iter().map(String::as_str).collect::<Vec<_>>(),
                    true,
                )?;
                Ok(text)
            }
            "check" => {
                let env = environment(request)?;
                let paths = words(request, "paths")?
                    .into_iter()
                    .map(std::path::PathBuf::from)
                    .collect::<Vec<_>>();
                let fix = matches!(request.field("fix"), Value::Bool(true));
                let dry = matches!(request.field("dryRun"), Value::Bool(true));
                let report = env.run_files(&paths, directory()?, fix, dry)?;
                Ok(report.host_report(fix, dry))
            }
            "compile" => {
                let args = words(request, "arguments")?;
                let (input, options) = args.split_first().ok_or("missing input")?;
                let env = environment(request)?;
                let profile =
                    command::host_profile(env.libraries, env.prelude, env.modules.into_iter());
                let out = command::compile_document(
                    &profile,
                    directory()?,
                    input,
                    options,
                    std::iter::empty(),
                    loom_tools::driver::validate_bundled,
                )
                .map_err(|e| e.to_string())?;
                Ok(encode(&object([
                    ("exitCode", Value::Int(out.status.into())),
                    ("stdout", Value::string(&out.stdout)),
                    ("stderr", Value::string(&out.stderr)),
                ])))
            }
            "usage" => {
                let text = if matches!(request.field("developer"), Value::Bool(true)) {
                    command::HELP.trim_end_matches('\n')
                } else {
                    command::USAGE
                };
                let flags = words(request, "flags")?
                    .iter()
                    .map(|s| format!("[{s}]"))
                    .collect::<Vec<_>>()
                    .join(" ");
                Ok(text
                    .replace("loomc", field(request, "command")?)
                    .replace("[--host-prelude]", &flags))
            }
            "scaffold" => {
                let files = scaffold::create(
                    directory()?,
                    field(request, "kind")?,
                    request.string("path"),
                )?;
                Ok(encode(&Value::list(
                    files
                        .into_iter()
                        .map(|p| Value::string(&p.to_string_lossy()))
                        .collect(),
                )))
            }
            "templates" => {
                let files = scaffold::contents(field(request, "kind")?, field(request, "name")?)?;
                Ok(encode(&Value::list(
                    files
                        .into_iter()
                        .map(|(name, text)| {
                            object([
                                ("name", Value::string(&name)),
                                ("text", Value::string(&text)),
                            ])
                        })
                        .collect(),
                )))
            }
            _ => Err("unknown tool operation".into()),
        }
    }
}
