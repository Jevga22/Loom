use crate::{
    check::Environment,
    profile::{Profile, manifest},
    runner::Fonts,
};
use loom_compiler::{Prelude, Trust};
use loom_runtime::number::parse_double;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

#[derive(Default)]
pub struct Arguments<'a> {
    pub words: Vec<&'a str>,
    pub values: BTreeMap<&'a str, &'a str>,
    pub libraries: Vec<&'a str>,
    pub flags: BTreeSet<&'a str>,
    pub json: bool,
}

impl<'a> Arguments<'a> {
    pub fn parse(
        command: &str,
        args: &'a [String],
        allowed: &[&str],
        flags: &[&str],
    ) -> Result<Self, String> {
        let mut parsed = Self::default();
        parsed.json = args.iter().any(|s| s == "--json");
        let mut words = args.iter().map(String::as_str).filter(|s| *s != "--json");
        while let Some(word) = words.next() {
            if flags.contains(&word) {
                parsed.flags.insert(word);
            } else if allowed.contains(&word) {
                let value = words
                    .next()
                    .filter(|w| !w.starts_with("--"))
                    .ok_or_else(|| format!("{word} requires one value"))?;
                if word == "--library" {
                    parsed.libraries.push(value)
                } else if parsed.values.insert(word, value).is_some() {
                    return Err(format!("{word} requires one value"));
                }
            } else if word.starts_with('-') {
                return Err(format!("unknown option {word} for loomc {command}"));
            } else {
                parsed.words.push(word)
            }
        }
        Ok(parsed)
    }
    pub fn for_host(
        command: &str,
        args: &'a [String],
        program: &str,
        flags: &[&str],
        usage: bool,
    ) -> Result<(Self, bool), String> {
        let mut options = vec!["--repo"];
        let mut switches = flags.to_vec();
        let extra: &[&str] = match command {
            "new" | "previews" => &[],
            "check" => {
                switches.extend(["--dry-run", "--fix"]);
                &OPTIONS[1..]
            }
            "tool" | "tools" | "docs" => {
                if command == "docs" {
                    switches.push("--help");
                    options.push("--out");
                }
                &["--profile", "--prelude", "--library", "--overrides"]
            }
            "contract-test" => &["--profile", "--contracts", "--prelude", "--reference"],
            "diff" => &["--points", "--color"],
            "find" => &["--profile"],
            "task" => &["--tokens", "--element", "--variants"],
            "record" => &[
                "--step",
                "--scenario",
                "--width",
                "--element",
                "--anonymize",
            ],
            "budget" | "validate" | "query" => {
                options.extend(["--scenario", "--profile", "--prelude", "--library"]);
                match command {
                    "query" => &["--tokens", "--width"],
                    "validate" => &["--inset", "--width"],
                    _ => &[],
                }
            }
            _ => {
                options.extend(&OPTIONS[1..]);
                match command {
                    "graph" => &["--limit", "--offset"],
                    "ast" => &["--output"],
                    "bench" => &["--runs", "--fixture", "--snapshots", "--output"],
                    "test" => &["--scenario", "--filter"],
                    "tree" => &[
                        "--scenario",
                        "--element",
                        "--question",
                        "--tokens",
                        "--width",
                    ],
                    "profile" => &["--scenario", "--top"],
                    "run" => &["--scenario", "--journal"],
                    "shot" => {
                        switches.extend(["--dark", "--rtl"]);
                        &["--scenario", "--all"]
                    }
                    _ => return Err(format!("unknown command {command}. Run {program} help.")),
                }
            }
        };
        options.extend(extra);
        let parsed = Self::parse(command, args, &options, &switches)
            .map_err(|e| e.replacen(" for loomc ", &format!(" for {program} "), 1))?;
        let range = match command {
            "check" | "contract-test" => 0..=1,
            "tools" => 0..=0,
            "new" | "tool" => 1..=2,
            "previews" | "task" => 3..=3,
            "ast" | "diff" | "query" => 2..=2,
            "shot" if !parsed.values.contains_key("--all") => 2..=2,
            "bench" | "find" | "docs" => 0..=usize::MAX,
            _ => 1..=1,
        };
        if !range.contains(&parsed.words.len()) {
            return match command {
                "new" if usage => Ok((parsed, true)),
                "tool" | "tools" => Ok((parsed, true)),
                "contract-test" => Err("Expected at most one component name".into()),
                _ => Err(format!(
                    "wrong number of arguments for {program} {command}. Run {program} help."
                )),
            };
        }
        if parsed.flags.contains("--dry-run") && !parsed.flags.contains("--fix") {
            return Err("--dry-run needs --fix".into());
        }
        Ok((parsed, false))
    }

    fn trust(&self) -> Result<Trust, String> {
        let trust = match self.values.get("--trust").copied().unwrap_or("app") {
            "app" => Trust::App,
            "user" => Trust::User,
            "untrusted" => Trust::Untrusted,
            _ => return Err("--trust takes untrusted, user or app".into()),
        };
        Ok(trust)
    }

    pub fn integer(&self, name: &str) -> Result<Option<i64>, String> {
        self.values
            .get(name)
            .map(|text| match name {
                "--top" => text
                    .parse()
                    .ok()
                    .filter(|&n| n > 0)
                    .ok_or_else(|| "--top takes a positive number".to_owned()),
                _ => text.parse().map_err(|_| format!("{name} takes an integer")),
            })
            .transpose()
    }

    pub fn anonymize(&self) -> Result<bool, String> {
        match self.values.get("--anonymize").copied().unwrap_or("false") {
            "true" => Ok(true),
            "false" => Ok(false),
            _ => Err("--anonymize takes true or false".into()),
        }
    }

    pub fn numeric_options(&self) -> [loom_compiler::Record; 3] {
        use loom_compiler::{Record, Value};
        let mut integers = Record::empty();
        let mut bits = Record::empty();
        let mut issues = Record::empty();
        match self.trust() {
            Ok(trust) => integers.set(
                "--trust",
                Value::Int(match trust {
                    Trust::Untrusted => 0,
                    Trust::User => 1,
                    Trust::App => 2,
                }),
            ),
            Err(message) => issues.set("--trust", Value::string(&message)),
        }
        for &name in self.values.keys() {
            let value = match name {
                "--width" | "--inset" => self
                    .number(name)
                    .map(|v| (v.map(|x| x.to_bits() as i64), &mut bits)),
                "--anonymize" => self
                    .anonymize()
                    .map(|yes| (Some(i64::from(yes)), &mut integers)),
                "--limit" | "--offset" | "--tokens" | "--top" | "--step" => {
                    self.integer(name).map(|v| (v, &mut integers))
                }
                _ => continue,
            };
            match value {
                Ok((Some(n), out)) => out.set(name, Value::Int(n)),
                Ok((None, _)) => {}
                Err(message) => issues.set(name, Value::string(&message)),
            }
        }
        [integers, bits, issues]
    }

    pub(crate) fn number(&self, name: &str) -> Result<Option<f64>, String> {
        self.values
            .get(name)
            .map(|value| parse_double(value).ok_or_else(|| format!("{name} takes a number")))
            .transpose()
    }
    pub fn require(
        &self,
        command: &str,
        range: std::ops::RangeInclusive<usize>,
    ) -> Result<(), String> {
        if range.contains(&self.words.len()) {
            Ok(())
        } else {
            Err(format!(
                "wrong number of arguments for loomc {command}. Run loomc help."
            ))
        }
    }
    pub fn runtime_environment(&self) -> Result<Configured, String> {
        self.runtime_environment_with(|_, _| {})
    }
    pub(crate) fn runtime_environment_with(
        &self,
        observe: impl FnMut(&loom_compiler::libraries::Library, &crate::Value),
    ) -> Result<Configured, String> {
        let mut configured = self.environment_with(observe)?;
        let folder = |p: &Profile| p.theme_directory.clone();
        let mut theme_directory = configured.profile.as_ref().and_then(folder);
        let mut root = configured.root.clone();
        if configured
            .profile
            .as_ref()
            .is_some_and(|p| p.name == "Telegram")
        {
            theme_directory.get_or_insert_with(|| "tools/loom/theme".into());
            let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
            root = root.or_else(|| {
                let mut folders = cwd.ancestors();
                let found = folders.find(|p| p.join("Telegram-Mac").is_dir());
                found.map(Path::to_owned)
            });
            if let Some(root) = &root {
                configured.env.strings = crate::runner::strings::telegram(root);
            }
        }
        if let (Some(root), Some(directory)) = (root, theme_directory) {
            configured.env.themes = crate::theme_export::themes(&root.join(directory)).into();
        }
        Ok(configured)
    }
    pub fn environment(&self) -> Result<Configured, String> {
        self.environment_with(|_, _| {})
    }
    pub(crate) fn environment_with(
        &self,
        observe: impl FnMut(&loom_compiler::libraries::Library, &crate::Value),
    ) -> Result<Configured, String> {
        let mut configured = self.environment_from(Environment::default(), observe)?;
        if let Some((_, source)) = &configured.prelude {
            configured.env.prelude = Some(Prelude::parse(source).map_err(|e| e.to_string())?)
        }
        Ok(configured)
    }
    pub(crate) fn environment_from(
        &self,
        base: Environment,
        mut observe: impl FnMut(&loom_compiler::libraries::Library, &crate::Value),
    ) -> Result<Configured, String> {
        let trust = self.trust()?;
        let mut env = Environment { trust, ..base };
        let mut profile = None;
        let mut profile_inputs = Vec::new();
        let mut prelude = None;
        if let Some(&dir) = self.values.get("--profile") {
            let mut p = Profile::load_with(Path::new(dir), &mut observe, &mut |path| {
                profile_inputs.push(path.to_owned());
            })
            .map_err(|e| format!("{dir}: {e}"))?;
            if let Some(source) = &p.prelude {
                prelude = Some((p.prelude_path.clone(), source.clone()));
            }
            env.libraries = loom_compiler::libraries::Libraries::standard();
            for lib in &p.libraries {
                env.libraries.declare(lib.clone())
            }
            env.modules.append(&mut p.modules);
            profile = Some(p);
        }
        if let Some(&path) = self.values.get("--prelude") {
            let text =
                fs::read_to_string(path).map_err(|_| format!("{path}: cannot read the prelude"))?;
            prelude = Some((
                Some(Path::new(path).canonicalize().map_err(|e| e.to_string())?),
                text,
            ));
        }
        for &path in &self.libraries {
            let (lib, raw) = manifest(Path::new(path)).map_err(|e| format!("{path}: {e}"))?;
            if !env.libraries.has_library(&lib.name) {
                observe(&lib, &raw);
                env.libraries.declare(lib)
            }
        }
        Ok(Configured {
            env,
            profile,
            profile_inputs,
            prelude,
            root: self.values.get("--repo").map(PathBuf::from),
        })
    }
}

pub struct Configured {
    pub env: Environment,
    pub profile: Option<Profile>,
    pub(crate) profile_inputs: Vec<PathBuf>,
    pub prelude: Option<(Option<PathBuf>, String)>,
    pub root: Option<PathBuf>,
}

impl Configured {
    pub(crate) fn discover_repository(mut self) -> Result<Self, String> {
        if self.root.is_none() && self.profile.as_ref().is_some_and(|p| p.name == "Telegram") {
            let cwd = std::env::current_dir().map_err(|error| error.to_string())?;
            self.root = cwd
                .ancestors()
                .find(|path| path.join("packages/Loom/Package.swift").is_file())
                .map(Path::to_owned);
        }
        Ok(self)
    }

    pub fn measured_with(mut self, fonts: Fonts) -> Self {
        self.env.fonts = fonts;
        self
    }
}

pub const OPTIONS: &[&str] = &["--repo", "--profile", "--prelude", "--library", "--trust"];
pub fn file_command(
    root: &Path,
    name: &str,
    args: &[String],
    program: &str,
    show_usage: bool,
) -> Result<String, String> {
    use crate::protocol::{encode, object};
    use loom_compiler::Value;
    let (parsed, usage) = Arguments::for_host(name, args, program, &[], show_usage)?;
    match name {
        "new" if usage => Ok(encode(&object([
            ("ok", Value::Bool(false)),
            ("exitCode", Value::Int(2)),
            ("message", Value::string(&format!("{}\n", crate::scaffold::usage(program)))),
        ]))),
        "new" => crate::scaffold::hosted(root, &parsed.words),
        "diff" => crate::elements::hosted(
            root,
            &parsed.words,
            parsed.values.get("--points").copied().unwrap_or("0"),
            parsed.values.get("--color").copied().unwrap_or("0"),
        ),
        _ => Err(format!("unknown file command {name}")),
    }
}

pub fn launch(args: &[String], root: &Path, program: &str, flags: &[String]) -> Option<String> {
    use crate::protocol::{encode, object};
    use loom_compiler::Value;
    let outcome = |status, stdout: &str, stderr: &str| {
        Some(encode(&object([
            ("exitCode", Value::Int(status)),
            ("stdout", Value::string(stdout)),
            ("stderr", Value::string(stderr)),
        ])))
    };
    let usage = || help(program, flags, false);
    let command = match args.get(1).map(String::as_str) {
        Some("help" | "--help" | "-h") => return outcome(0, &usage(), ""),
        None => return outcome(2, "", &usage()),
        Some("export-profile") if args.get(2).is_none_or(|s| s.starts_with('-')) => {
            return outcome(2, "", &usage());
        }
        Some(command) => command,
    };
    let option = match command {
        "test" => "--test",
        "shot" => "--shot",
        "tree" => "--inspect, or --shot with --tree",
        "query" => "--query",
        "validate" => "--validate",
        "run" => "--journal",
        "profile" => "--profile",
        "budget" => "--budget",
        "record" => "--record",
        "previews" => "--previews",
        "task" | "bench" => "",
        _ => return None,
    };
    if fs::metadata(root.join(command)).is_ok_and(|info| !info.is_dir()) {
        return None;
    }
    let mut reason = format!("{program} {command} is only in the macOS {program}");
    if !option.is_empty() {
        reason.push_str(&format!(
            ". On Linux and Windows use LoomDesktop {option} from Devkit/desktop"
        ));
    }
    if args.iter().any(|arg| arg == "--json") {
        let message = encode(&object([
            ("error", Value::string(&reason)),
            ("ok", Value::Bool(false)),
        ]));
        outcome(2, &format!("{message}\n"), "")
    } else {
        outcome(2, "", &format!("{reason}\n"))
    }
}

pub fn help(program: &str, flags: &[String], developer: bool) -> String {
    use loom_compiler::command;
    let text = if developer {
        command::HELP.trim_end_matches('\n')
    } else {
        command::USAGE
    };
    let options = flags
        .iter()
        .map(|s| format!("[{s}]"))
        .collect::<Vec<_>>()
        .join(" ");
    text.replace("loomc", program)
        .replace("[--host-prelude]", &options)
}

#[cfg(test)]
mod numeric_tests {
    use super::*;
    use loom_compiler::Value;

    #[test]
    fn host_defers_numeric_errors_until_each_option_is_used() {
        let args = ["screen", "--width", "-inf", "--tokens", "10.1"].map(str::to_owned);
        let (options, _) = Arguments::for_host("tree", &args, "loom", &[], false).unwrap();
        let [_, bits, errors] = options.numeric_options();
        assert_eq!(
            bits.get("--width"),
            Some(&Value::Int(f64::NEG_INFINITY.to_bits() as i64))
        );
        assert_eq!(
            errors.get("--tokens").and_then(Value::as_str),
            Some("--tokens takes an integer")
        );
        let args = ["screen", "--top", "0"].map(str::to_owned);
        let (options, _) = Arguments::for_host("profile", &args, "loom", &[], false).unwrap();
        assert_eq!(
            options.integer("--top").unwrap_err(),
            "--top takes a positive number"
        );
    }
}

#[cfg(test)]
mod file_command_tests {
    use super::*;
    use loom_compiler::{json, language::Fields};

    #[test]
    fn usage_and_failures_keep_the_callers_program_name() {
        let root = Path::new(".");
        let command = |name, args: &[String], usage| file_command(root, name, args, "local", usage);
        let usage = command("new", &[], true).unwrap();
        let report = json::read(usage.as_bytes(), 128, 8, true).unwrap();
        assert_eq!(report.integer("exitCode"), Some(2));
        assert_eq!(report.string("message"), Some("Usage: local new <screen|component|plugin> [path] [--json]\n"));
        assert_eq!(
            command("new", &["--json".into()], false).unwrap_err(),
            "wrong number of arguments for local new. Run local help."
        );
        assert_eq!(
            command("diff", &["a".into()], true).unwrap_err(),
            "wrong number of arguments for local diff. Run local help."
        );
    }
}
