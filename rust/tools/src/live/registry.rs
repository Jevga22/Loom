use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;
use super::poll::Watch;
use super::inputs::{Inputs, Reload, canonical, read_source, MEBIBYTE};

use super::paths::{
    delete_extension, directory_of, path_text, resolved_file,
};
use super::revisions::{LiveRevisions, Subscription};
use super::rules::{LiveChange, LiveRules};

const APPEARANCE_ID: &str = ".appearance";
const PRELUDE_ID: &str = ".prelude";
const LIBRARIES_ID: &str = ".libraries";
const MOCKS_ID: &str = ".mocks";
const SOURCE_PREFIX: &str = ".source:";

/// Language, then key, then text: `[String: [String: String]]`.
pub type Strings = BTreeMap<String, BTreeMap<String, String>>;

#[derive(Clone, Debug, PartialEq)]
pub struct Font {
    pub size: f64,
    pub weight: String,
}

/// The theme file of a checkout: color and font overrides.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Appearance {
    pub colors: Option<BTreeMap<String, String>>,
    pub fonts: Option<BTreeMap<String, Font>>,
}

impl Appearance {
    /// Reads the file as `JSONDecoder` does: a wrong type anywhere, or a missing font field, rejects it.
    fn decode(bytes: &[u8]) -> Option<Self> {
        use loom_compiler::Value;
        let Value::Record(root) = crate::json::read(bytes, usize::MAX, usize::MAX, false)? else {
            return None;
        };
        let colors = match root.get("colors") {
            None | Some(Value::Null) => None,
            Some(Value::Record(record)) => {
                let mut colors = BTreeMap::new();
                for (key, value) in record.iter() {
                    let Value::String(text) = value else {
                        return None;
                    };
                    colors.insert(key.to_string(), text.to_string());
                }
                Some(colors)
            }
            Some(_) => return None,
        };
        let fonts = match root.get("fonts") {
            None | Some(Value::Null) => None,
            Some(Value::Record(record)) => {
                let mut fonts = BTreeMap::new();
                for (key, value) in record.iter() {
                    let Value::Record(font) = value else {
                        return None;
                    };
                    let size = match font.get("size")? {
                        Value::Int(number) => *number as f64,
                        Value::Double(number) => *number,
                        _ => return None,
                    };
                    let Value::String(weight) = font.get("weight")? else {
                        return None;
                    };
                    fonts.insert(
                        key.to_string(),
                        Font {
                            size,
                            weight: weight.to_string(),
                        },
                    );
                }
                Some(fonts)
            }
            Some(_) => return None,
        };
        Some(Self { colors, fonts })
    }
}

/// `LoomModuleSource`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModuleSource {
    pub id: String,
    pub text: String,
    pub bytes: Option<Vec<u8>>,
}

/// `LoomCompilation.Failure`: a transient one means the compile service was unreachable, not that the
/// source is wrong.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompileFailure {
    pub message: String,
    pub transient: bool,
}

/// `LoomModuleResolver`: a module path and the id of the importing module, or the screen itself.
pub type Resolver<'a> = dyn FnMut(&str, Option<&str>) -> Result<ModuleSource, String> + 'a;

/// What the registry asks of a compiler. `in_process` is the second try after the compile service failed.
pub trait Compiler {
    fn compile(
        &mut self,
        source: &str,
        source_id: &str,
        prelude: &str,
        libraries: &[u8],
        in_process: bool,
        modules: &mut Resolver,
    ) -> Result<Vec<u8>, CompileFailure>;

    /// `LoomCompiler.loadsOnlyModules`: the source only loads modules (it declares no screen of its own).
    fn loads_only_modules(
        &mut self,
        _source: &str,
        _source_id: &str,
        _modules: &mut Resolver,
    ) -> bool {
        false
    }
}

/// The contract check of an override against its bundled baseline: `Err` carries the message of the problem.
pub type BaselineCheck = Box<dyn FnMut(&str, &[u8], &Path) -> Result<(), String>>;

pub struct Options {
    pub prelude: String,
    pub prelude_path: Option<String>,
    pub prelude_families_path: Option<String>,
    pub libraries: Vec<u8>,
    pub libraries_path: Option<String>,
    pub read_prelude: Box<dyn FnMut() -> Option<String>>,
    pub read_libraries: Box<dyn FnMut() -> Option<Vec<u8>>>,
    pub read_strings: Box<dyn FnMut() -> Option<Strings>>,
    pub source_directories: Vec<String>,
    pub localization_directory: Option<String>,
    pub theme_override_path: Option<String>,
    pub debounce: Duration,
    pub longest_delay: Duration,
    pub baseline_check: Option<BaselineCheck>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            prelude: String::new(),
            prelude_path: None,
            prelude_families_path: None,
            libraries: Vec::new(),
            libraries_path: None,
            read_prelude: Box::new(|| None),
            read_libraries: Box::new(|| None),
            read_strings: Box::new(|| None),
            source_directories: vec!["packages".to_string()],
            localization_directory: None,
            theme_override_path: None,
            debounce: Duration::from_millis(150),
            longest_delay: Duration::from_secs(1),
            baseline_check: None,
        }
    }
}

/// `LoomLiveRegistry`: the checkout's screens, compiled again when the files under them change.
pub struct LiveRegistry<C: Compiler> {
    pub revisions: LiveRevisions,
    root: PathBuf,
    rules: LiveRules,
    compiler: C,
    options: Options,
    current_prelude: String,
    strings: Strings,
    appearance: Appearance,
    current_libraries: Vec<u8>,
    libraries_revision: u64,
    libraries_are_bundled: bool,
    service_refused: bool,
    registered: BTreeMap<String, PathBuf>,
    paths: BTreeMap<String, String>,
    inputs: Inputs,
    watch: Watch,
}

impl<C: Compiler> LiveRegistry<C> {
    /// Creates the registry and runs its first pass, the one Swift queues right after `init`: index the
    /// sources, read the prelude, libraries and appearance, and tell the observers of sources.
    pub fn new(root: &Path, options: Options, compiler: C) -> Self {
        let root = canonical(root);
        let absolute = |path: &str| join(&root, path);
        let rules = LiveRules {
            theme_path: options.theme_override_path.as_deref().map(absolute),
            prelude_path: options.prelude_path.as_deref().map(absolute),
            libraries_path: options.libraries_path.as_deref().map(absolute),
            prelude_families_directory: options
                .prelude_families_path
                .as_deref()
                .map(|path| absolute(path) + "/"),
        };
        let mut registry = Self {
            revisions: LiveRevisions::new(),
            rules,
            compiler,
            current_prelude: options.prelude.clone(),
            strings: Strings::new(),
            appearance: Appearance::default(),
            current_libraries: options.libraries.clone(),
            libraries_revision: 0,
            libraries_are_bundled: true,
            service_refused: false,
            registered: BTreeMap::new(),
            paths: BTreeMap::new(),
            inputs: Inputs::default(),
            watch: Watch::default(),
            root,
            options,
        };
        registry.index_sources();
        registry.reload_prelude();
        if registry.reload_libraries() {
            let ids: BTreeSet<String> = registry
                .registered
                .keys()
                .cloned()
                .chain(registry.revisions.snapshot_ids())
                .collect();
            registry.reload(&ids, &BTreeSet::new());
        }
        for id in registry.revisions.observed_ids() {
            if id.starts_with(SOURCE_PREFIX) {
                registry.revisions.notify(&id);
            }
        }
        registry.reload_appearance();
        let localization = registry.options.localization_directory.as_deref().map(|path| join(&registry.root, path));
        registry.watch.configure(&registry.rules, localization.as_deref());
        registry
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn compiler(&self) -> &C {
        &self.compiler
    }

    pub fn prelude(&self) -> &str {
        &self.current_prelude
    }

    pub fn libraries(&self) -> &[u8] {
        &self.current_libraries
    }

    pub fn declarations_changed(&self) -> bool {
        !self.libraries_are_bundled
    }

    pub fn libraries_revision(&self) -> u64 {
        self.libraries_revision
    }

    pub fn appearance(&self) -> &Appearance {
        &self.appearance
    }

    pub fn source_url(&self, id: &str) -> Option<&str> {
        self.paths.get(id).map(String::as_str)
    }

    pub fn checkout_source(&self, id: &str) -> Option<String> {
        self.source_url(id)
            .and_then(|path| read_source(&self.root, Path::new(path)))
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
    }

    pub fn observe_libraries(&self, handler: impl FnMut() + 'static) -> Subscription {
        self.revisions.subscribe(LIBRARIES_ID, handler)
    }

    pub fn observe_mocks(&self, handler: impl FnMut() + 'static) -> Subscription {
        self.revisions.subscribe(MOCKS_ID, handler)
    }

    pub fn observe_appearance(&self, handler: impl FnMut() + 'static) -> Subscription {
        self.revisions.subscribe(APPEARANCE_ID, handler)
    }

    pub fn observe_prelude(&self, handler: impl FnMut() + 'static) -> Subscription {
        self.revisions.subscribe(PRELUDE_ID, handler)
    }

    /// Subscribes to the text of a source file (`.source:id`), as the editor does.
    pub fn observe_source(&self, id: &str, handler: impl FnMut() + 'static) -> Subscription {
        self.revisions
            .subscribe(&format!("{SOURCE_PREFIX}{id}"), handler)
    }

    pub fn open_screen_ids(&self) -> Vec<String> {
        self.revisions
            .observed_ids()
            .into_iter()
            .filter(|id| !id.starts_with('.'))
            .collect()
    }

    pub fn mock_url(&self, id: &str) -> Option<PathBuf> {
        let source = self.source_url(id)?;
        let stem = delete_extension(source);
        ["mock.json", "mock.loom"]
            .iter()
            .map(|extension| PathBuf::from(format!("{stem}.{extension}")))
            .find(|path| path.exists())
    }

    pub fn localization_keys(&self, language: &str) -> Vec<String> {
        self.strings
            .get(language)
            .map(|keys| keys.keys().cloned().collect())
            .unwrap_or_default()
    }

    pub fn localized(&self, key: &str, language: &str) -> Option<&str> {
        self.strings.get(language)?.get(key).map(String::as_str)
    }

    pub fn compilations(&self, id: &str) -> u64 {
        self.inputs.compilations(id)
    }

    /// Registers a bundled screen and compiles its checkout, if it is new.
    pub fn register(&mut self, id: &str, bundled_source: &Path) {
        if self.registered.contains_key(id) {
            return;
        }
        self.registered
            .insert(id.to_string(), bundled_source.to_path_buf());
        self.reload(&BTreeSet::from([id.to_string()]), &BTreeSet::new());
    }

    /// File events as the host gets them. The batch is flushed once it is quiet for the debounce, or the
    /// longest delay after the first event of the burst.
    pub fn deliver(&mut self, changed_paths: &[String], rescan: bool, now: Duration) {
        self.watch.deliver(
            &self.rules, changed_paths, rescan, now,
            self.options.debounce, self.options.longest_delay,
        );
    }

    /// When the scheduled flush is due, if one is.
    pub fn next_flush(&self) -> Option<Duration> {
        self.watch.flush_at
    }

    /// Runs the scheduled flush if it is due at `now`.
    pub fn run_due(&mut self, now: Duration) {
        if self.watch.flush_at.is_some_and(|due| due <= now) {
            self.flush_pending();
        }
    }

    pub fn flush_pending(&mut self) {
        let (paths, rescan) = self.watch.take();
        self.changed(&paths, rescan);
    }

    /// One pass of the polling that stands in for file events: stamps of the shared files, the open
    /// screens and the modules they may import, against the stamps of the pass before.
    pub fn poll(&mut self, now: Duration) {
        let watched: Vec<String> = self
            .revisions
            .observed_ids()
            .iter()
            .filter_map(|id| id.strip_prefix(SOURCE_PREFIX))
            .map(str::to_string)
            .collect();
        let mut ids: BTreeSet<&String> = self.registered.keys().collect();
        ids.extend(watched.iter());
        let sources = ids.into_iter().filter_map(|id| {
            let path = self.paths.get(id)?;
            let imports = self.inputs.imports(id);
            Some((path.as_str(), imports))
        });
        let changes = self.watch.poll(sources);
        if !changes.is_empty() {
            self.deliver(&changes, false, now);
        }
    }

    fn theme_path(&self) -> Option<PathBuf> {
        self.options
            .theme_override_path
            .as_ref()
            .map(|path| PathBuf::from(join(&self.root, path)))
    }

    fn reload_appearance(&mut self) {
        let next = match self.theme_path().filter(|path| path.exists()) {
            Some(path) => fs::read(path)
                .ok()
                .and_then(|bytes| Appearance::decode(&bytes)),
            None => Some(Appearance::default()),
        };
        let next_strings = (self.options.read_strings)();
        let changed = next.as_ref().is_some_and(|next| self.appearance != *next)
            || next_strings
                .as_ref()
                .is_some_and(|next| self.strings != *next);
        if let Some(next) = next {
            self.appearance = next;
        }
        if let Some(next) = next_strings {
            self.strings = next;
        }
        if changed {
            self.revisions.notify(APPEARANCE_ID);
        }
    }

    fn index_sources(&mut self) {
        self.paths = self.rules.index_sources(&self.root);
    }

    fn reload_prelude(&mut self) {
        let next = (self.options.read_prelude)().unwrap_or_else(|| self.options.prelude.clone());
        let changed = self.current_prelude != next;
        self.inputs.prelude = (next != self.options.prelude).then(|| next.as_str().into());
        self.current_prelude = next;
        if changed {
            self.revisions.notify(PRELUDE_ID);
        }
    }

    fn reload_libraries(&mut self) -> bool {
        if self.rules.libraries_path.is_none() {
            return false;
        }
        let Some(next) = (self.options.read_libraries)() else {
            return false;
        };
        let changed = self.current_libraries != next;
        if changed {
            self.libraries_are_bundled = next == self.options.libraries;
            self.current_libraries = if self.libraries_are_bundled {
                self.options.libraries.clone()
            } else {
                next
            };
            self.libraries_revision += 1;
            self.revisions.notify(LIBRARIES_ID);
        }
        changed
    }

    fn changed(&mut self, changed_paths: &BTreeSet<String>, rescan: bool) {
        let change = LiveChange::new(changed_paths, rescan, &self.rules);
        if change.reloads_prelude {
            self.reload_prelude();
        }
        let libraries_changed = change.reloads_libraries && self.reload_libraries();
        if change.reloads_appearance {
            self.reload_appearance();
        }
        if change.reloads_mocks {
            self.revisions.notify(MOCKS_ID);
        }

        let indexed = self.paths.clone();
        let ids: BTreeSet<String> = self
            .registered
            .keys()
            .cloned()
            .chain(self.revisions.snapshot_ids())
            .collect();
        if change.needs_index(&indexed.values().cloned().collect()) {
            self.index_sources();
        }
        let location = |id: &str| self.paths.get(id).or_else(|| indexed.get(id)).cloned();
        let source_ids = change.source_ids(location);
        let dependents: BTreeSet<String> = ids
            .iter()
            .filter(|id| {
                if !self.inputs.imports(id) {
                    return false;
                }
                let Some(source) = self.paths.get(*id).or_else(|| indexed.get(*id)) else {
                    return false;
                };
                change.touches_imports(source)
            })
            .cloned()
            .collect();
        for id in self.inputs.notifications(
            &self.root, &self.paths, &change, &source_ids, self.revisions.observed_ids(),
        ) {
            self.revisions.notify(&id);
        }
        let (next, retrying) = change.recompiles(&ids, &source_ids, &dependents, libraries_changed);
        self.reload(&next, &retrying);
    }

    fn reload(&mut self, ids: &BTreeSet<String>, retrying_failures: &BTreeSet<String>) {
        if ids.is_empty() {
            return;
        }
        let prelude = self.current_prelude.clone();
        let libraries = self.current_libraries.clone();
        let libraries_revision = self.libraries_revision;
        let compiles_in_process = !self.libraries_are_bundled || self.service_refused;
        let observed = self.revisions.observed_ids();
        let order: Vec<String> = ids
            .intersection(&observed)
            .chain(ids.difference(&observed))
            .cloned()
            .collect();
        for id in order {
            let bundled = self.registered.get(&id).cloned();
            let snapshot = self.revisions.snapshot(&id);
            if bundled.is_none() && snapshot.is_none() && !observed.contains(&id) {
                continue;
            }
            let has_snapshot = snapshot.is_some_and(|snapshot| snapshot.has_document());
            let mut pending = match self.inputs.prepare(
                &self.root,
                &id,
                self.paths.get(&id).map(Path::new),
                bundled.as_deref(),
                libraries_revision,
                retrying_failures.contains(&id),
            ) {
                Reload::Keep => continue,
                Reload::Revert => {
                    if has_snapshot {
                        self.revisions.publish_retained(&id, false);
                    }
                    continue;
                }
                Reload::Prepare(pending) => pending,
            };
            let directory = PathBuf::from(directory_of(&path_text(&pending.path)));
            let source_id = pending.source_id();
            if pending.check_bundle.is_some() {
                let loads = {
                    let (source, recorded) = pending.parts();
                    let mut resolver = file_resolver(&directory, recorded);
                    self.compiler.loads_only_modules(source, &source_id, &mut resolver)
                };
                if loads && pending.matches_bundle() {
                    self.inputs.finish(pending, false, false);
                    if has_snapshot {
                        self.revisions.publish_retained(&id, false);
                    }
                    continue;
                }
                self.inputs.compile(&mut pending);
            }
            let (source, recorded) = pending.parts();
            let outcome = self.compile(
                source,
                &source_id,
                &prelude,
                &libraries,
                compiles_in_process,
                &directory,
                recorded,
            );
            let outcome =
                outcome.and_then(
                    |document| match (&bundled, &mut self.options.baseline_check) {
                        (Some(bundled), Some(check)) => check(&id, &document, bundled)
                            .map(|()| document)
                            .map_err(|message| CompileFailure {
                                message,
                                transient: false,
                            }),
                        _ => Ok(document),
                    },
                );
            let transient = outcome.as_ref().is_err_and(|failure| failure.transient);
            self.inputs.finish(pending, outcome.is_err(), transient);
            if let Ok(document) = outcome {
                self.revisions.publish_compiled(&id, document);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn compile(
        &mut self,
        source: &str,
        source_id: &str,
        prelude: &str,
        libraries: &[u8],
        in_process: bool,
        directory: &Path,
        recorded: &mut BTreeMap<String, Vec<u8>>,
    ) -> Result<Vec<u8>, CompileFailure> {
        let mut resolver = file_resolver(directory, recorded);
        let first = self.compiler.compile(
            source,
            source_id,
            prelude,
            libraries,
            in_process,
            &mut resolver,
        );
        match first {
            Err(failure) if failure.transient && !in_process => {
                self.service_refused = true;
                self.compiler
                    .compile(source, source_id, prelude, libraries, true, &mut resolver)
            }
            other => other,
        }
    }

}

fn join(root: &Path, relative: &str) -> String {
    format!(
        "{}/{}",
        path_text(root).trim_end_matches('/'),
        relative
    )
}

/// `LoomModules.fileResolver`: modules are read below the screen's directory, and each one read is recorded.
fn file_resolver<'a>(
    root: &Path,
    recorded: &'a mut BTreeMap<String, Vec<u8>>,
) -> impl FnMut(&str, Option<&str>) -> Result<ModuleSource, String> + 'a {
    let root = resolved_file(root);
    let mut prefix = path_text(&root);
    if !prefix.ends_with('/') {
        prefix.push('/');
    }
    move |path, importer| {
        let base = match importer {
            Some(importer) => {
                let Some(relative) = importer.strip_prefix(&prefix) else {
                    return Err("module importer leaves the source directory".to_string());
                };
                PathBuf::from(directory_of(&join(&root, relative)))
            }
            None => root.clone(),
        };
        let file = resolved_file(&PathBuf::from(join(&base, path)));
        let Some(relative) = path_text(&file)
            .strip_prefix(&prefix)
            .map(str::to_string)
        else {
            return Err("module path leaves the source directory".to_string());
        };
        let info = match fs::metadata(&file) {
            Ok(info) => info,
            Err(error) => return Err(error.to_string()),
        };
        if !info.is_file() || info.len() > MEBIBYTE {
            return Err("module must be a regular file of at most 1 MiB".to_string());
        }
        let bytes = fs::read(&file).map_err(|error| error.to_string())?;
        if bytes.len() as u64 > MEBIBYTE {
            return Err("module must be at most 1 MiB".to_string());
        }
        let binary = file.extension().is_some_and(|extension| {
            let extension = extension.to_string_lossy().to_lowercase();
            extension == "ase" || extension == "aseprite"
        });
        let text = if binary {
            String::new()
        } else {
            String::from_utf8(bytes.clone())
                .map_err(|_| "module must be UTF-8 and at most 1 MiB".to_string())?
        };
        recorded.insert(path_text(&file), bytes.clone());
        let _ = relative;
        Ok(ModuleSource {
            id: path_text(&file),
            text,
            bytes: binary.then_some(bytes),
        })
    }
}
