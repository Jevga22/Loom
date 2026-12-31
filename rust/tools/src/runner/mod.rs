pub use loom_mockups as mockups;
pub mod answers;
pub mod ast;
pub mod bench;
pub mod budget;
mod commands;
pub mod elements;
pub mod contract_rules;
pub mod contracts;
pub mod deliveries;
pub mod drive;
pub mod profile;
pub mod run;
pub mod expression;
pub mod live;
mod locale;
mod lookup;
pub mod menus;
mod mocks;
mod surroundings;
pub mod preview;
pub mod previews;
mod screen;
pub(crate) mod screen_check;
pub mod steps;
pub mod shot;
pub mod strings;
pub mod values;
mod viewport;

use crate::{
    Value,
    check::Environment,
    elements::query::contains_case_insensitive,
    files,
    fixture::{self, Block},
    protocol::{encode, object},
    scenario::{Scenario, Scenarios},
    theme_export::Decoded,
};
use loom_compiler::{Document, Options, libraries::Libraries};
use loom_runtime::environment::{Translations, asks_letters};
use screen::Screen;
use std::{
    fs,
    path::{Component, Path, PathBuf},
    sync::Arc,
};
pub use viewport::{Fonts, LayoutHost};

type Functions = std::collections::BTreeMap<String, loom_compiler::DocumentFunction>;

pub struct Test {
    file: String,
    name: String,
    scenario: Option<String>,
    line: u32,
    error: Option<String>,
    /// Async functions and sources the test asked with no mock. They decide nothing.
    unanswered: Vec<String>,
}

impl Test {
    fn notes(&self) -> impl Iterator<Item = String> + '_ {
        self.unanswered.iter().map(|name| format!("no answer given for `{name}`"))
    }
}

pub struct Report(pub Vec<Test>);

impl Report {
    pub fn failed(&self) -> usize {
        self.0.iter().filter(|t| t.error.is_some()).count()
    }
    pub fn summary(&self) -> String {
        let failed = self.failed();
        let mut lines = vec![format!("{} passed, {failed} failed", self.0.len() - failed)];
        for test in &self.0 {
            if let Some(e) = &test.error {
                lines.push(format!("{}:{} {}: {e}", test.file, test.line, test.name))
            }
            for note in test.notes() {
                lines.push(format!("{}:{} {}: {note}", test.file, test.line, test.name))
            }
        }
        lines.join("\n")
    }
    pub fn json(&self) -> String {
        let failed = self.failed();
        let tests = self
            .0
            .iter()
            .map(|test| {
                let mut data = object([
                    ("file", Value::string(&test.file)),
                    ("name", Value::string(&test.name)),
                    ("line", Value::Int(test.line.into())),
                ]);
                if let Value::Record(r) = &mut data {
                    if let Some(s) = &test.scenario {
                        r.set("scenario", Value::string(s))
                    }
                    if let Some(e) = &test.error {
                        r.set("error", Value::string(e))
                    }
                    if !test.unanswered.is_empty() {
                        let notes = test.notes().map(|note| Value::string(&note)).collect();
                        r.set("notes", Value::list(notes))
                    }
                }
                data
            })
            .collect();
        encode(&object([
            ("ok", Value::Bool(failed == 0)),
            ("passed", Value::Int((self.0.len() - failed) as i64)),
            ("failed", Value::Int(failed as i64)),
            ("tests", Value::list(tests)),
        ]))
    }
}

use crate::check::discovery::test_files;

#[derive(Clone, Default)]
pub(crate) struct Site {
    place: Option<Value>,
    components: Vec<Value>,
}
struct Prepared<'a> {
    sites: Vec<Site>,
    compiled: Document,
    functions: Functions,
    translations: Arc<Translations>,
    bytes: Vec<u8>,
    registry: &'a Libraries,
    trust: loom_compiler::Trust,
    fonts: Fonts,
    themes: Arc<[(String, Decoded)]>,
    journal: Option<std::rc::Rc<run::Log>>,
    invoke: Option<Value>,
    host_functions: Option<crate::check::HostFunctions>,
    system: Option<crate::check::System>,
    simulate_mocks: bool,
    observer: Option<screen::Observer>,
}

impl Prepared<'_> {
    fn execute(&self, block: Block, scenarios: &Scenarios, test: &mut Test) -> Result<(), String> {
        let mut steps = block.steps.as_slice();
        if let Some(step) = steps
            .first()
            .filter(|s| matches!(s.name.as_str(), "scenario" | "fixture"))
        {
            test.line = step.line;
            let args = commands::Args::read(step, &expression::Constant)?;
            let keys = args.named.keys().map(String::as_str).collect::<Vec<_>>();
            test.scenario = Some(steps::identifier(args.name, &args.pos, &keys, true)?.into());
            steps = &steps[1..];
        }
        let scenario = scenarios.resolve(test.scenario.as_deref().unwrap_or("default"))?;
        scenario.validate(&self.compiled, self.registry)?;
        Screen::run(self, scenario, |screen| {
            let mut play = || {
                if let Some(value) = &self.invoke {
                    screen.start_with(value)?
                }
                for action in &scenario.actions {
                    screen.action(action)?
                }
                for step in steps {
                    test.line = step.line;
                    screen.command(step)?
                }
                Ok(())
            };
            let result = play();
            test.unanswered = screen.unanswered.clone();
            result
        })
    }
}

fn run_file<'a>(
    file: &Path,
    selected_runner: impl FnOnce(&Path) -> Result<Runner<'a>, String>,
    filter: Option<&str>,
    selected: Option<&str>,
    report: &mut Report,
) -> Result<(), (u32, String)> {
    let read = |p: &Path| fs::read_to_string(p).map_err(|e| (1, e.to_string()));
    let source = read(file)?;
    let mut blocks = fixture::parse(source.trim_start_matches('\u{feff}'), "test")
        .map_err(|e| (e.line, e.to_string()))?;
    if blocks.is_empty() {
        return Err((1, "expected at least one test".into()));
    }
    if let Some(query) = filter.filter(|query| !query.is_empty()) {
        blocks.retain(|block| contains_case_insensitive(&block.name, query));
    }
    if blocks.is_empty() {
        return Ok(());
    }
    let screen = file.with_extension("").with_extension("loom");
    let runner = match selected_runner(&screen) {
        Ok(runner) => runner,
        Err(error) => {
            report.0.extend(blocks.into_iter().map(|block| Test {
                file: file.to_string_lossy().into_owned(),
                name: block.name,
                scenario: selected.map(str::to_owned),
                line: block.line,
                error: Some(error.clone()),
                unanswered: vec![],
            }));
            return Ok(());
        }
    };
    let env = runner.env;
    let source = match &env.source {
        Some(source) => source.clone(),
        None => read(&screen)?,
    };
    let text = source.trim_start_matches('\u{feff}');
    let libraries = registry(&screen, env).map_err(|e| (1, e))?;
    let registry = libraries.as_ref();
    let compile =
        |source: &str| compiled_with_observer(&screen, source, env, registry, true, &|_| {});
    let mut result = compile(text);
    if result
        .as_ref()
        .is_err_and(|e| e.message == "no views" && e.file.is_none())
        && files::is_module(text)
    {
        result = compile(&format!("{text}\nSpacer()\n"));
    }
    let compiled = match result {
        Ok(c) => c,
        Err(e) => {
            report.0.push(Test {
                file: e
                    .file
                    .map(PathBuf::from)
                    .map(files::report_path)
                    .unwrap_or(screen)
                    .to_string_lossy()
                    .into_owned(),
                name: format!(
                    "{} did not run, the screen does not compile",
                    file.file_name().unwrap().to_string_lossy()
                ),
                line: e.line,
                scenario: selected.map(str::to_owned),
                error: Some(e.message),
                unanswered: vec![],
            });
            return Ok(());
        }
    };
    let scenarios = Scenarios::load(&screen).map_err(|s| (1, s))?;
    let prepared = runner
        .prepare(compiled.document, registry, compiled.document_functions)
        .map_err(|e| (1, e))?;
    for block in blocks {
        let mut test = Test {
            file: file.to_string_lossy().into_owned(),
            name: block.name.clone(),
            scenario: selected.map(str::to_owned),
            line: block.line,
            error: None,
            unanswered: vec![],
        };
        test.error = prepared.execute(block, &scenarios, &mut test).err();
        report.0.push(test)
    }
    Ok(())
}

pub fn run(
    path: &Path,
    env: &Environment,
    filter: Option<&str>,
    selected: Option<&str>,
) -> Result<Report, String> {
    run_as(path, path, env, filter, selected, None)
}

pub(crate) fn run_as(
    path: &Path,
    name: &Path,
    env: &Environment,
    filter: Option<&str>,
    selected: Option<&str>,
    catalog: Option<&str>,
) -> Result<Report, String> {
    let mut report = Report(vec![]);
    let shared = std::cell::OnceCell::new();
    let runner = |screen: &Path| {
        if catalog.is_none()
            && let Some(path) = strings::nearby(screen, env)
        {
            return Runner::with_catalog(env, &path);
        }
        shared
            .get_or_init(|| match catalog {
                Some(path) => Runner::with_catalog(env, Path::new(path)),
                None => Runner::new(env),
            })
            .clone()
    };
    for file in test_files(path, name)? {
        if let Err((line, e)) = run_file(&file, runner, filter, selected, &mut report) {
            report.0.push(Test {
                file: file.to_string_lossy().into_owned(),
                name: file
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                scenario: selected.map(str::to_owned),
                line,
                error: Some(e),
                unanswered: vec![],
            })
        }
    }
    if report.0.is_empty() {
        return Err(format!(
            "no tests matched {}",
            filter.unwrap_or("the selection")
        ));
    }
    Ok(report)
}

pub fn nearby(screen: &Path, name: &str) -> Option<PathBuf> {
    let mut screen = std::path::absolute(screen).ok()?;
    if screen.components().any(|part| part == Component::ParentDir) {
        screen = files::entry_path(&screen).ok()?;
    }
    screen
        .ancestors()
        .skip(1)
        .take(4)
        .flat_map(|folder| [folder.join(name), folder.join("assets").join(name)])
        .find(|path| path.is_file())
}

pub(crate) fn nearby_prelude(screen: &Path, env: &Environment) -> Option<PathBuf> {
    if env.trust != loom_compiler::Trust::App || env.prelude.is_some() {
        return None;
    }
    nearby(screen, "prelude/prelude.loom").or_else(|| nearby(screen, "prelude.loom"))
}

fn screen_inputs(file: &Path, env: &mut Environment) -> Result<(), String> {
    if let std::borrow::Cow::Owned(libraries) = registry(file, env)? {
        env.libraries = libraries;
    }
    strings::load_nearby(file, env)
}

fn compiled<'a>(
    file: &Path,
    source: &str,
    env: &'a Environment,
    symbols: bool,
) -> Result<(loom_compiler::Compiled, std::borrow::Cow<'a, Libraries>), String> {
    let libraries = registry(file, env)?;
    let compiled = compiled_with(file, source, env, &libraries, symbols)?;
    Ok((compiled, libraries))
}

fn compiled_with(
    file: &Path,
    source: &str,
    env: &Environment,
    libraries: &Libraries,
    symbols: bool,
) -> Result<loom_compiler::Compiled, String> {
    compiled_with_observer(file, source, env, libraries, symbols, &|_| {})
        .map_err(|error| placed(&error))
}

fn placed(error: &loom_compiler::CompileError) -> String {
    match &error.file {
        Some(file) => format!("{}:{error}", files::report_path(file.into()).display()),
        None => error.to_string(),
    }
}

pub(crate) fn compiled_with_observer(
    file: &Path,
    source: &str,
    env: &Environment,
    libraries: &Libraries,
    symbols: bool,
    observe: &dyn Fn(&Path),
) -> Result<loom_compiler::Compiled, loom_compiler::CompileError> {
    let local;
    let prelude = if let Some(path) = nearby_prelude(file, env) {
        observe(&path);
        let source = crate::profile::read_text(&path)
            .map_err(|e| loom_compiler::CompileError::new(format!("{}: {e}", path.display()), 1, 1))?;
        local = loom_compiler::Prelude::parse(&source).map_err(|mut error| {
            error.file.get_or_insert_with(|| path.to_string_lossy().into_owned());
            error
        })?;
        Some(&local)
    } else {
        env.prelude.as_ref()
    };
    let root = files::module_root(file);
    let resolve = |name: &str, from: Option<&str>| env.resolve_observing(root, name, from, observe);
    let options = Options {
        libraries,
        trust: env.trust,
        prelude,
        resolver: Some(&resolve),
        source_id: file.to_str(),
        lints: false,
        pixels: false,
    };
    let source = source.trim_start_matches('\u{feff}');
    if symbols {
        files::compile_symbols(file, source, &options)
    } else {
        files::compile_file(source, &options, false)
    }
}

pub(crate) fn sites(compiled: &loom_compiler::Compiled, name: impl Fn(Option<&str>) -> String) -> Vec<Site> {
    const COMPONENTS: usize = 12;
    let mut sites = vec![Site::default(); compiled.document.nodes.len()];
    let Some(symbols) = &compiled.symbols else {
        return sites;
    };
    let place = |site: &loom_compiler::SourceSite| {
        let file = name(site.file.as_deref());
        format!("{file}:{}:{}", site.line, site.column)
    };
    for (&node, site) in &symbols.node_sites {
        sites[node as usize].place = Some(Value::string(&place(site)))
    }
    let call = |index: i32| symbols.calls.get(usize::try_from(index).ok()?);
    for (&node, &index) in &symbols.node_calls {
        sites[node as usize].components = std::iter::successors(call(index), |c| call(c.parent?))
            .take(COMPONENTS)
            .map(|c| Value::string(&format!("{}@{}", c.name, place(&c.site))))
            .collect()
    }
    sites
}

pub(crate) fn registry<'a>(
    screen: &Path,
    env: &'a Environment,
) -> Result<std::borrow::Cow<'a, Libraries>, String> {
    use std::borrow::Cow;
    let manifest = screen.with_extension("libraries.json");
    if manifest.exists() {
        let library = crate::profile::library(&manifest)?;
        if !env.libraries.has_library(&library.name) {
            let mut local = env.libraries.clone();
            local.declare(library);
            return Ok(Cow::Owned(local));
        }
    }
    Ok(Cow::Borrowed(&env.libraries))
}
fn prepare<'a>(
    doc: Document,
    registry: &'a Libraries,
    env: &'a Environment,
    functions: Functions,
) -> Result<Prepared<'a>, String> {
    Runner::new(env)?.prepare(doc, registry, functions)
}

#[derive(Clone)]
struct Runner<'a> {
    env: &'a Environment,
    translations: Arc<Translations>,
}

impl<'a> Runner<'a> {
    fn new(env: &'a Environment) -> Result<Self, String> {
        Self::with_strings(env, &env.strings)
    }

    fn with_catalog(env: &'a Environment, path: &Path) -> Result<Self, String> {
        Self::with_strings(env, &strings::load(path)?)
    }

    fn with_strings(
        env: &'a Environment,
        strings: &std::collections::HashMap<String, String>,
    ) -> Result<Self, String> {
        let pairs = strings.iter().map(|(k, v)| (k.as_str(), v.as_str()));
        Ok(Self {
            env,
            translations: Arc::new(Translations::new(pairs).map_err(values::reason)?),
        })
    }

    fn prepare<'r>(
        &self,
        doc: Document,
        registry: &'r Libraries,
        functions: Functions,
    ) -> Result<Prepared<'r>, String> {
        let fonts = match self.env.fonts {
            Fonts::Host(open)
                if self.env.functions.is_none()
                    && doc.functions.iter().any(|name| asks_letters(name))
                    && open(&Scenario::default()).text_queries().is_none() =>
            {
                eprintln!("this page measures text itself, so its letters are 7×16 pt");
                Fonts::Fixed
            }
            fonts => fonts,
        };
        Ok(Prepared {
            sites: vec![],
            translations: self.translations.clone(),
            bytes: doc.encoded().map_err(str::to_string)?,
            compiled: doc,
            functions,
            registry,
            trust: self.env.trust,
            fonts,
            themes: self.env.themes.clone(),
            journal: None,
            invoke: self.env.invoke.clone(),
            host_functions: self.env.functions.clone(),
            system: self.env.system.clone(),
            simulate_mocks: false,
            observer: None,
        })
    }
}
pub mod graph;

#[test]
fn missing_explicit_strings_are_reported_under_the_selected_test_name() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Sources/LoomCompiler/Docs/recipes");
    let file = folder.join("profile.recipe.test.loom");
    let missing = folder.join("missing.strings");
    let report = run_as(
        &file, &file, &Environment::default(), Some("header collapses"), None, missing.to_str(),
    ).unwrap();
    assert_eq!(report.failed(), 1);
    let text = report.summary();
    assert!(text.starts_with("0 passed, 1 failed"), "{text}");
    assert!(text.contains("the header collapses as the list scrolls:"), "{text}");
}

#[test]
fn a_test_with_no_answer_says_so_whether_it_passed_or_not() {
    let test = |error: Option<&str>| Test {
        file: "card.test.loom".into(),
        name: "a card".into(),
        scenario: None,
        line: 1,
        error: error.map(str::to_owned),
        unanswered: vec!["app.load".into()],
    };
    let report = Report(vec![test(None), test(Some("no"))]);
    let note = "card.test.loom:1 a card: no answer given for `app.load`";
    assert_eq!(report.summary(), format!("1 passed, 1 failed\n{note}\ncard.test.loom:1 a card: no\n{note}"));
    assert_eq!(report.failed(), 1);
    assert_eq!(report.json().matches("\"notes\":[\"no answer given for `app.load`\"]").count(), 2);
}
