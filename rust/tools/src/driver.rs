mod prelude;

use crate::{arguments::Arguments, check_command, runner::Fonts};
use loom_compiler::command::{finish, print};

use std::{
    fs,
    io::{self, Write},
    process::ExitCode,
};

pub fn validate_bundled(bytes: &[u8]) -> Result<(), String> {
    use loom_runtime::{binary::DecodeProfile, document::decode};
    decode(bytes, DecodeProfile::Bundled)
        .map(|_| ())
        .map_err(|error| error.to_string())
}

pub fn drives_file(args: &[String]) -> bool {
    matches!(args, [file, flag, ..] if file != "export-profile" && flag == "--drive")
}

pub fn checks_file(args: &[String]) -> bool {
    matches!(args, [file, flag, ..] if file != "export-profile" && flag == "--check")
}

pub fn handles(args: &[String]) -> bool {
    drives_file(args)
        || checks_file(args)
        || matches!(
            args.first().map(String::as_str),
            Some(
                "export-profile"
                    | "tools"
                    | "tool"
                    | "find"
                    | "contract-test"
                    | "ast"
                    | "diff"
                    | "shot"
                    | "previews"
                    | "graph"
                    | "new"
                    | "drive"
                    | "inspect"
                    | "bench"
                    | "budget"
                    | "run"
                    | "profile"
                    | "survey"
                    | "test"
                    | "task"
                    | "validate"
                    | "tree"
                    | "query"
                    | "record"
                    | "skin-check"
                    | "mcp"
                    | "lsp"
                    | "check"
                    | "docs"
                    | "fmt"
            )
        )
}

pub fn with_deep_stack(run: impl FnOnce() -> ExitCode + Send) -> ExitCode {
    std::thread::scope(|scope| {
        let worker = std::thread::Builder::new().stack_size(16 << 20);
        match worker.spawn_scoped(scope, run).map(|run| run.join()) {
            Ok(Ok(status)) => status,
            Ok(Err(panic)) => std::panic::resume_unwind(panic),
            Err(error) => {
                eprintln!("{error}");
                ExitCode::FAILURE
            }
        }
    })
}

pub fn run(args: &[String]) -> ExitCode {
    run_with_shot(args, crate::runner::shot::command)
}

pub fn run_with_shot(
    args: &[String],
    shot: impl Fn(&[String]) -> Result<String, String>,
) -> ExitCode {
    run_with_captures(
        args,
        |command| command(Fonts::Fixed),
        shot,
        |_| Err("previews needs the desktop-tools build of loom-tools for text and labels".into()),
    )
}

pub fn run_with_captures(
    args: &[String],
    measured: impl FnOnce(&dyn Fn(Fonts) -> ExitCode) -> ExitCode,
    shot: impl Fn(&[String]) -> Result<String, String>,
    previews: impl Fn(&[String]) -> Result<String, String>,
) -> ExitCode {
    run_with_desktop(
        args,
        |run| measured(&|fonts| run(fonts, None)),
        shot,
        previews,
    )
}

pub fn run_with_desktop(
    args: &[String],
    desktop: impl FnOnce(
        &dyn Fn(Fonts, Option<&crate::runner::shot::Paint<'_>>) -> ExitCode,
    ) -> ExitCode,
    shot: impl Fn(&[String]) -> Result<String, String>,
    previews: impl Fn(&[String]) -> Result<String, String>,
) -> ExitCode {
    if args.first().is_some_and(|s| s == "drive") && args.iter().any(|a| a == "--mcp") {
        let result = (|| {
            let options = crate::arguments::Arguments::parse(
                "drive",
                &args[1..],
                &["--mcp", "--prelude"],
                &[],
            )?;
            options.require("drive", 0..=0)?;
            let server = crate::mcp::project::Project::open(
                std::path::Path::new(options.values["--mcp"]),
                options.values.get("--prelude").map(|s| s.to_string()),
            )?;
            server
                .serve(io::stdin().lock(), io::stdout().lock())
                .map_err(|e| e.to_string())
        })();
        return match result {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e}");
                ExitCode::from(2)
            }
        };
    }
    if drives_file(args) {
        use crate::arguments::OPTIONS;
        let serve = |fonts, paint: Option<&crate::runner::shot::Paint<'_>>| {
            let mut options = OPTIONS.to_vec();
            options.extend([
                "--scale",
                "--scenario",
                "--strings",
                "--theme",
                "--icons",
                "--out",
                "--data",
                "--media",
            ]);
            let parsed = Arguments::parse("drive", args, &options, &["--drive"])?;
            parsed.require("drive", 1..=1)?;
            let mut setup = prelude::desktop(&parsed)?.measured_with(fonts);
            let file = std::path::Path::new(parsed.words[0])
                .canonicalize()
                .map_err(|e| e.to_string())?;
            if let Some(path) = parsed.values.get("--strings") {
                setup.env.strings = crate::runner::strings::load(std::path::Path::new(path))?;
            } else {
                crate::runner::strings::load_nearby(&file, &mut setup.env)?;
            }
            if parsed.values.get("--data") == Some(&"long") {
                for text in setup.env.strings.values_mut() {
                    *text = crate::runner::screen_check::longer(text);
                }
            }
            crate::runner::drive::serve_desktop(
                &file,
                &setup.env,
                parsed
                    .values
                    .get("--scenario")
                    .copied()
                    .unwrap_or("default"),
                crate::runner::drive::Desktop::new(&file, &parsed, &setup, paint)?,
                io::stdin().lock(),
                io::stdout().lock(),
            )
        };
        return desktop(&|fonts, paint| match serve(fonts, paint) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e}");
                ExitCode::FAILURE
            }
        });
    }
    if checks_file(args) {
        return desktop(&|fonts, paint| match check_screen(args, fonts, paint) {
            Ok(true) => ExitCode::SUCCESS,
            Ok(false) => ExitCode::FAILURE,
            Err(e) => {
                eprintln!("{e}");
                ExitCode::from(2)
            }
        });
    }
    if let [cmd, args @ ..] = args
        && matches!(cmd.as_str(), "tool" | "tools")
    {
        if matches!(
            Arguments::for_host(cmd, args, "loomc", &[], true),
            Ok((_, true))
        ) {
            eprint!("{}", loom_compiler::command::USAGE);
            return ExitCode::from(2);
        }
        let finish = |result| verdict(&[], result);
        return if cmd == "tool" && args.iter().any(|arg| arg == "loom_render") {
            desktop(&|fonts, paint| {
                finish(crate::agent::command_with_desktop(
                    cmd, args, &previews, fonts, paint,
                ))
            })
        } else {
            finish(crate::agent::command_with_desktop(
                cmd,
                args,
                &previews,
                Fonts::Fixed,
                None,
            ))
        };
    }
    let measured = |run: &dyn Fn(Fonts) -> ExitCode| desktop(&|fonts, _| run(fonts));
    match args {
        [cmd, args @ ..] if cmd == "task" => measured(&|fonts| {
            verdict(args, crate::agent::task::command_with_fonts(args, fonts))
        }),
        [cmd, args @ ..] if cmd == "export-profile" => {
            if args.first().is_none_or(|dir| dir.starts_with('-')) {
                eprint!("{}", loom_compiler::command::USAGE);
                return ExitCode::from(2);
            }
            command_result(&[], crate::export::command(args))
        }
        [cmd, args @ ..] if cmd == "find" => match crate::find::command(args) {
            Ok((text, ok)) => {
                let status = exit(ok);
                if !ok && cfg!(target_os = "macos") && !args.iter().any(|v| v == "--json") {
                    eprintln!("{text}");
                    status
                } else {
                    line(&text, status)
                }
            }
            Err(e) => command_result(args, Err(e)),
        },
        [cmd, args @ ..] if cmd == "contract-test" => {
            measured(&|fonts| verdict(args, crate::runner::contracts::command(args, fonts)))
        }
        [cmd, args @ ..] if cmd == "budget" => {
            measured(&|fonts| verdict(args, crate::runner::budget::command(args, fonts)))
        }
        [cmd, args @ ..] if cmd == "ast" => command_result(args, crate::runner::ast::command(args)),
        [cmd, args @ ..] if cmd == "diff" => command_result(args, crate::elements::command(args)),
        [cmd, args @ ..] if cmd == "shot" => command_result(args, shot(args)),
        [cmd, args @ ..] if cmd == "previews" => command_result(args, previews(args)),
        [cmd, args @ ..] if cmd == "graph" => {
            command_result(args, crate::runner::graph::command(args))
        }
        [cmd, args @ ..] if cmd == "run" => {
            measured(&|fonts| command_result(args, crate::runner::run::command(args, fonts)))
        }
        [cmd, args @ ..] if cmd == "bench" => measured(&|fonts| {
            command_result(
                args,
                crate::runner::bench::command_with_fonts(args, fonts, &shot),
            )
        }),
        [cmd, args @ ..] if cmd == "profile" => measured(&|fonts| {
            command_result(
                args,
                crate::runner::profile::command_with_fonts(args, fonts),
            )
        }),
        [cmd, args @ ..] if cmd == "inspect" => {
            measured(&|fonts| match crate::runner::drive::inspect(args, fonts) {
                Ok(_) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::from(2)
                }
            })
        }
        [cmd, args @ ..] if cmd == "validate" => {
            measured(&|fonts| command_result(args, crate::runner::drive::validate(args, fonts)))
        }
        [cmd, args @ ..] if cmd == "tree" => {
            measured(&|fonts| command_result(args, crate::runner::drive::tree(args, fonts)))
        }
        [cmd, args @ ..] if cmd == "query" => {
            measured(&|fonts| command_result(args, crate::runner::drive::query(args, fonts)))
        }
        [cmd, args @ ..] if cmd == "record" => {
            measured(&|fonts| command_result(args, crate::runner::drive::record(args, fonts)))
        }
        [cmd, args @ ..] if cmd == "new" => {
            let portable = cfg!(any(target_os = "linux", windows));
            match crate::scaffold::command_with_usage(args, portable) {
                Err((2, usage)) => {
                    eprintln!("{usage}");
                    ExitCode::from(2)
                }
                result => command_result(args, result.map_err(|(_, message)| message)),
            }
        }
        [cmd, args @ ..] if cmd == "drive" || cmd == "survey" => {
            use crate::runner::drive;
            let report = |result: Result<String, String>| match result {
                Ok(text) => line(&text, ExitCode::SUCCESS),
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::from(2)
                }
            };
            if cmd == "survey" || drive::is_survey(args) {
                report(drive::survey(args))
            } else {
                measured(&|fonts| report(drive::command_with_fonts(args, fonts)))
            }
        }
        [cmd, args @ ..] if cmd == "test" => {
            use crate::{
                arguments::{Arguments, OPTIONS},
                docs::quote,
                runner,
            };
            let json = args.iter().any(|s| s == "--json");
            let test = |fonts| {
                let mut options = OPTIONS.to_vec();
                options.extend(["--filter", "--scenario", "--strings"]);
                let parsed = Arguments::parse("test", args, &options, &[])?;
                parsed.require("test", 1..=1)?;
                let configured = parsed.runtime_environment()?.measured_with(fonts);
                let name = crate::files::named_screen(configured.root.as_deref(), parsed.words[0])
                    .ok_or_else(|| format!("screen or path not found: {}", parsed.words[0]))?;
                let folder = name
                    .is_dir()
                    .then(|| name.canonicalize())
                    .transpose()
                    .map_err(|e| e.to_string())?;
                runner::run_as(
                    folder.as_deref().unwrap_or(&name),
                    &name,
                    &configured.env,
                    parsed.values.get("--filter").copied(),
                    parsed.values.get("--scenario").copied(),
                    parsed.values.get("--strings").copied(),
                )
            };
            measured(&|fonts| match test(fonts) {
                Ok(report) => {
                    let status = exit(report.failed() == 0);
                    let text = if json { report.json() } else { report.summary() };
                    line(&text, status)
                }
                Err(error) => {
                    if json {
                        let text = format!("{{\"error\":{},\"ok\":false}}", quote(&error));
                        line(&text, ExitCode::FAILURE)
                    } else {
                        eprintln!("{error}");
                        ExitCode::FAILURE
                    }
                }
            })
        }
        [cmd, args @ ..] if cmd == "skin-check" => {
            let Some(opts) = crate::skin::Options::parse(args) else {
                eprintln!("{}", crate::skin::USAGE);
                return ExitCode::from(2);
            };
            let (success, message) = opts.run();
            line(&message, exit(success))
        }
        [cmd, args @ ..] if cmd == "mcp" => {
            let name = match args {
                [] => None,
                [flag, name] if flag == "--name" => Some(name.clone()),
                _ => {
                    eprintln!("Usage: loom mcp [--name <name>]");
                    return ExitCode::FAILURE;
                }
            };
            let mut server =
                crate::mcp::Server::new(
                    name,
                    |_, _, _| Err(crate::mcp::client::UNAVAILABLE.into()),
                );
            match server.serve(io::stdin().lock(), io::stdout().lock()) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::FAILURE
                }
            }
        }
        [cmd, args @ ..] if cmd == "lsp" => {
            ExitCode::from(crate::lsp::launch::Launch::new(args).run())
        }

        [cmd, args @ ..] if cmd == "check" => check_command::run(args),
        [cmd, args @ ..] if cmd == "docs" => command_result(args, crate::docs::run(args)),
        [cmd, path] if cmd == "fmt" => match fs::read_to_string(path).and_then(|source| {
            let text = crate::formatter::format_closed(&source, "    ")
                .ok_or_else(|| io::Error::other("a string is not closed"))?;
            io::stdout().lock().write_all(text.as_bytes())
        }) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("{path}: {error}");
                ExitCode::FAILURE
            }
        },
        _ => {
            eprintln!("usage: loom-tools fmt <file>");
            ExitCode::from(2)
        }
    }
}

fn check_screen(
    args: &[String],
    fonts: Fonts,
    paint: Option<&crate::runner::shot::Paint<'_>>,
) -> Result<bool, String> {
    use crate::{arguments::OPTIONS, runner::screen_check, scenario::Scenarios};
    let paint = paint.ok_or("--check needs the desktop-tools build of loom-tools for text and pictures")?;
    let mut options = OPTIONS.to_vec();
    options.extend([
        "--data", "--steps", "--find", "--scenario", "--mock", "--size", "--scale", "--strings", "--theme", "--media", "--icons",
        "--pictures",
    ]);
    let mut args = args.to_vec();
    let json = match args.iter().position(|arg| arg == "--json") {
        Some(at) if at + 1 < args.len() => args.drain(at..at + 2).nth(1),
        Some(_) => return Err("--json needs a value".into()),
        None => None,
    };
    let parsed = Arguments::parse("check", &args, &options, &["--check"])?;
    parsed.require("check", 1..=1)?;
    let get = |name: &str| parsed.values.get(name).copied();
    let mut setup = prelude::desktop(&parsed)?.measured_with(fonts);
    let file = std::path::Path::new(parsed.words[0]).canonicalize().map_err(|e| e.to_string())?;
    match get("--strings") {
        Some(path) => setup.env.strings = crate::runner::strings::load(path.as_ref())?,
        None => crate::runner::strings::load_nearby(&file, &mut setup.env)?,
    }
    let scenarios = match get("--mock") {
        Some(path) => Scenarios::json(&fs::read(path).map_err(|e| format!("{path}: {e}"))?)?,
        None => Scenarios::load(&file)?,
    };
    let size = get("--size")
        .map(|text| {
            text.split_once('x')
                .and_then(|(w, h)| Some((w.parse::<f64>().ok()?, h.parse::<f64>().ok()?)))
                .filter(|(w, h)| [w, h].iter().all(|side| (1.0..=4096.).contains(*side)))
                .ok_or("--size needs WxH")
        })
        .transpose()?;
    let request = screen_check::Request {
        data: get("--data"),
        steps: get("--steps"),
        find: get("--find"),
        size,
        scale: crate::runner::drive::scale(&parsed)?,
        theme: get("--theme"),
        media: get("--media"),
        icons: get("--icons"),
        pictures: get("--pictures"),
        paint,
    };
    if let Some(pictures) = request.pictures {
        if request.theme.is_some_and(|theme| !theme.to_ascii_lowercase().ends_with(".json")) {
            return Err("--pictures needs both Day and Night; pass a theme file without a name".into());
        }
        if let Some(json) = &json {
            separate_report(json.as_ref(), pictures.as_ref())?;
        }
    }
    let scenario = scenarios.resolve(get("--scenario").unwrap_or("default"))?;
    let report = screen_check::run(&file, &setup.env, scenario, &request).map_err(|error| {
        let missing = get("--prelude").is_none() && error.contains("telegram:");
        error + if missing { "; pass --prelude with the app's prelude.loom" } else { "" }
    })?;
    if !report.is_clean() {
        print(&format!("{}\n", report.text())).map_err(|e| e.to_string())?;
    }
    if let Some(path) = json {
        fs::OpenOptions::new()
            .write(true)
            .truncate(request.pictures.is_none())
            .create(request.pictures.is_none())
            .create_new(request.pictures.is_some())
            .open(&path)
            .and_then(|mut file| file.write_all(report.json().as_bytes()))
            .map_err(|e| format!("{path}: {e}"))?;
    }
    if let (Some(count), Some(folder)) = (report.saved(), request.pictures) {
        print(&format!("Saved {count} pictures in {folder}\n")).map_err(|e| e.to_string())?;
    }
    for run in report.runs() {
        eprintln!("{run}");
    }
    Ok(report.is_clean())
}

fn separate_report(report: &std::path::Path, pictures: &std::path::Path) -> Result<(), String> {
    let placed = |path: &std::path::Path| {
        let path = std::path::absolute(path).ok()?;
        let folder = path.parent()?.canonicalize().ok().filter(|folder| folder.is_dir())?;
        Some(std::path::PathBuf::from(folder.join(path.file_name()?).to_string_lossy().to_lowercase()))
    };
    let report_place = placed(report).ok_or("--json needs an existing parent directory")?;
    if placed(pictures).is_some_and(|pictures| report_place.starts_with(pictures)) {
        return Err("--json must be outside the new picture directory".into());
    }
    if fs::symlink_metadata(report).is_ok() {
        return Err("--pictures requires a new --json file".into());
    }
    Ok(())
}

fn verdict(args: &[String], result: Result<(String, bool), String>) -> ExitCode {
    match result {
        Ok((text, passed)) => line(&text, exit(passed)),
        Err(e) => command_result(args, Err(e)),
    }
}

pub(crate) fn exit(ok: bool) -> ExitCode {
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn line(text: &str, status: ExitCode) -> ExitCode {
    finish(&format!("{text}\n"), status)
}

fn command_result(args: &[String], result: Result<String, String>) -> ExitCode {
    match result {
        Ok(message) => line(&message, ExitCode::SUCCESS),
        Err(e) => {
            if args.iter().any(|s| s == "--json") {
                let text = format!(r#"{{"error":{},"ok":false}}"#, crate::docs::quote(&e));
                return line(&text, ExitCode::FAILURE);
            } else if e.ends_with('\n') && !e.ends_with("\r\n") {
                eprint!("{e}")
            } else {
                eprintln!("{e}")
            }
            ExitCode::FAILURE
        }
    }
}
