#![forbid(unsafe_code)]

mod program;

use loom_compiler::{Options, Trust, libraries::Libraries};
use loom_tools::{
    Value,
    check::Environment,
    json,
    protocol::{self, Fields},
};
use program::{Folder, loomc, write};
use std::{
    collections::BTreeMap,
    env, fs,
    path::Path,
    process::{self, Command},
};

fn issues(report: &Value) -> Vec<(String, String, Option<i64>)> {
    let issues = report.field("issues").as_list().unwrap();
    let text = |issue: &Value, key| issue.string(key).unwrap().to_owned();
    issues
        .iter()
        .map(|issue| {
            (
                text(issue, "severity"),
                text(issue, "message"),
                issue.integer("line"),
            )
        })
        .collect()
}

fn counts(report: &Value) -> [i64; 4] {
    let found = issues(report);
    let of = |kind| found.iter().filter(|issue| issue.0 == kind).count() as i64;
    [
        report.integer("files").unwrap(),
        report.integer("checked").unwrap(),
        of("error"),
        of("skipped"),
    ]
}

#[test]
fn check_finds_a_telegram_screen_from_a_nested_directory() {
    let root = env::temp_dir().join(format!("loom-cli-check-{}", process::id()));
    let pages = root.join("packages/Chat/Sources/Chat/Loom");
    let cwd = root.join("packages/Loom");
    fs::create_dir(&root).unwrap();
    fs::create_dir_all(&pages).unwrap();
    fs::create_dir_all(&cwd).unwrap();
    fs::write(cwd.join("Package.swift"), "").unwrap();
    fs::write(pages.join("chat.list.loom"), r#"Text("Chat")"#).unwrap();
    fs::write(
        root.join("profile.json"),
        r#"{"name":"Telegram","libraries":[]}"#,
    )
    .unwrap();

    let check = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_loomc"))
            .current_dir(&cwd)
            .args(["check", "chat.list", "--json"])
            .args(args)
            .output()
            .unwrap()
    };
    let found = check(&["--profile", "../.."]);
    assert!(found.status.success(), "{found:?}");
    let explicit = check(&["--profile", "../..", "--repo", "../.."]);
    assert_eq!(found.stdout, explicit.stdout);
    let other = check(&["--profile", "../..", "--repo", "."]);
    assert!(!other.status.success());
    assert!(!check(&[]).status.success());
    fs::remove_dir_all(root).unwrap();
}

const LATE_ROW: &str = r#"import time
state rows = [1, 2]
state details = [:]
ScrollView {
    List {
        for row in rows key row {
            if details[row] == nil {
                Rect().frame(height: 24).onAppear { details[row] = await time.sleep(250) }
            } else {
                Text("Ready").frame(height: 64)
            }
        }
    }
}.frame(height: 200)
VStack { for item in rows key item { Text(item) } }"#;

#[test]
fn only_a_check_warns_about_rows_that_change_height() {
    let folder = Folder::new();
    write(&folder, "late.loom", LATE_ROW);
    let compiled = loomc(&folder, &["late.loom", "-o", "late.loomb"]);
    assert_eq!(compiled.code, Some(0), "{}", compiled.stderr);
    assert!(!compiled.stderr.contains("This list row changes height"));
    assert!(compiled.stderr.contains("This for loop builds every row"));
    assert!(folder.join("late.loomb").exists());
    let checked = loomc(&folder, &["check", "late.loom", "--json"]);
    assert_eq!(checked.code, Some(0), "{}", checked.stdout);
    let late = |found: &(String, String, _)| {
        found.0 == "warning" && found.1.starts_with("This list row changes height")
    };
    assert_eq!(
        issues(&json::parse(&checked.stdout).unwrap())
            .iter()
            .filter(|issue| late(issue))
            .count(),
        1
    );

    let libraries = Libraries::standard();
    let options = Options {
        trust: Trust::App,
        prelude: None,
        libraries: &libraries,
        source_id: None,
        resolver: None,
        lints: true,
        pixels: false,
    };
    let plain = loom_compiler::compile(LATE_ROW, &options).unwrap();
    let editor = loom_compiler::compile_with_performance_checks(LATE_ROW, &options).unwrap();
    let rows = |found: &[loom_compiler::CompileError]| {
        let late = found
            .iter()
            .filter(|w| w.message.starts_with("This list row changes height"));
        late.count()
    };
    assert_eq!(
        plain.document.encoded().unwrap(),
        editor.document.encoded().unwrap()
    );
    assert_eq!((rows(&plain.warnings), rows(&editor.warnings)), (0, 1));
}

#[test]
fn a_new_screen_passes_the_check_in_text_and_json() {
    let folder = Folder::new();
    let created = loomc(&folder, &["new", "screen", "demo.card"]);
    assert_eq!(created.code, Some(0), "{}", created.stderr);
    let plain = loomc(&folder, &["check", "demo.card.loom"]);
    assert_eq!(plain.code, Some(0), "{}", plain.stdout);
    let first = "Checked 3/3 files (1 screens, 2 sidecars), 0 errors, 0 warnings";
    assert!(plain.stdout.starts_with(first), "{}", plain.stdout);
    assert_eq!(plain.stderr, "");
    let checked = loomc(&folder, &["check", "demo.card.loom", "--json"]);
    assert_eq!(checked.code, Some(0), "{}", checked.stdout);
    let report = json::parse(&checked.stdout).unwrap();
    assert_eq!(report.field("ok"), &Value::Bool(true));
    assert_eq!(counts(&report), [3, 3, 0, 0]);
    assert!(report.integer("nodes").unwrap() > 0);
    assert!(issues(&report).is_empty());
}

#[cfg(unix)]
#[test]
fn a_folder_that_is_a_link_is_read() {
    let folder = Folder::new();
    write(&folder, "screens/card.loom", "Text(\"a\")\n");
    std::os::unix::fs::symlink(folder.join("screens"), folder.join("linked")).unwrap();
    for path in ["linked", "linked/"] {
        let checked = loomc(&folder, &["check", path]);
        assert_eq!(checked.code, Some(0), "{}", checked.stdout);
        assert!(
            checked.stdout.starts_with("Checked 1/1 files"),
            "{}",
            checked.stdout
        );
    }
    write(&folder, "screens/card.test.loom", "");
    let linked = folder.join("linked");
    let tests = loom_tools::check::discovery::test_files(&linked, &linked).unwrap();
    let names: Vec<_> = tests.iter().map(|file| file.file_name().unwrap()).collect();
    assert_eq!(names, ["card.test.loom"]);
}

#[test]
fn a_broken_screen_skips_its_mock_and_shows_the_place() {
    let folder = Folder::new();
    write(&folder, "broken.loom", "VStack { Text( }\n");
    write(&folder, "broken.mock.json", r#"{"state":{"x":1}}"#);
    let plain = loomc(&folder, &["check", "broken.loom"]);
    assert_eq!(plain.code, Some(1));
    let first = "Checked 0/2 files (1 screens, 1 sidecars), 1 errors, 0 warnings, 1 skipped\n";
    assert!(plain.stdout.starts_with(first), "{}", plain.stdout);
    assert!(plain.stdout.contains('^'), "{}", plain.stdout);
    let checked = loomc(&folder, &["check", "broken.loom", "--json"]);
    assert_eq!(checked.code, Some(1));
    let report = json::parse(&checked.stdout).unwrap();
    assert_eq!(report.field("ok"), &Value::Bool(false));
    let found = issues(&report);
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].0, "error");
    assert!(found[0].2.is_some());
    assert_eq!(found[1].0, "skipped");
    assert_eq!(found[1].1, "skipped: broken.loom does not compile");
}

#[test]
fn mocks_of_broken_screens_are_skipped_on_any_path_to_the_folder() {
    let root = Folder::new();
    let folder = root.join("screens");
    for name in ["first", "second", "sub/third"] {
        write(&folder, &format!("{name}.loom"), "VStack { Text( }\n");
        write(
            &folder,
            &format!("{name}.mock.json"),
            r#"{"state":{"x":1}}"#,
        );
    }
    write(&folder, "valid.loom", "Text(\"Hi\")\n");
    write(&folder, "valid.mock.json", "{}");
    let base = folder.to_str().unwrap();
    let paths = ["", "/", "/sub/..", "/./sub/../"].map(|end| format!("{base}{end}"));
    #[cfg(unix)]
    let paths = {
        std::os::unix::fs::symlink(&*root, root.join("link")).unwrap();
        let link = root.join("link");
        let mut paths = paths.to_vec();
        paths
            .extend(["/screens", "/screens/sub/../"].map(|end| format!("{}{end}", link.display())));
        paths
    };
    for path in &paths {
        let report = json::parse(&loomc(&folder, &["check", path, "--json"]).stdout).unwrap();
        assert_eq!(counts(&report), [8, 2, 3, 3], "{path}");
        let skipped = issues(&report)
            .into_iter()
            .filter(|issue| issue.0 == "skipped");
        assert_eq!(
            skipped.map(|issue| issue.1).collect::<Vec<_>>(),
            ["first", "second", "third"]
                .map(|name| format!("skipped: {name}.loom does not compile")),
            "{path}"
        );
    }
    let screen = format!("{base}/sub/../first.loom");
    let report = json::parse(&loomc(&folder, &["check", &screen, "--json"]).stdout).unwrap();
    assert_eq!(counts(&report), [2, 0, 1, 1]);
}

#[test]
fn a_mock_checked_alone_reports_its_screen() {
    let folder = Folder::new();
    write(&folder, "broken.loom", "VStack { Text( }\n");
    write(&folder, "broken.mock.json", r#"{"state":{"x":1}}"#);
    write(&folder, "missing.mock.json", "{}");
    let check = |mock: &str| {
        let path = folder.join(mock);
        let checked = loomc(&folder, &["check", path.to_str().unwrap(), "--json"]);
        json::parse(&checked.stdout).unwrap()
    };
    let file = |report: &Value| {
        let found = report.field("issues").as_list().unwrap();
        assert_eq!(found.len(), 1);
        fs::canonicalize(found[0].string("file").unwrap()).unwrap()
    };
    let report = check("broken.mock.json");
    assert_eq!(counts(&report), [1, 0, 1, 0]);
    assert_eq!(
        file(&report),
        folder.join("broken.loom").canonicalize().unwrap()
    );
    assert!(issues(&report)[0].2.is_some());
    let missing = check("missing.mock.json");
    assert_eq!(counts(&missing), [1, 0, 1, 0]);
    assert_eq!(
        file(&missing),
        folder.join("missing.mock.json").canonicalize().unwrap()
    );
}

#[test]
fn test_commands_and_mock_states_are_checked_with_their_screen() {
    let folder = Folder::new();
    let screen = "state title = \"Hi\"\nVStack { Text(title).id(\"t\") }\n";
    write(&folder, "card.loom", screen);
    write(
        &folder,
        "card.test.loom",
        r#"test "bad order and command" {
    tap("t")
    scenario("dark")
    inventedStep("t")
}"#,
    );
    write(&folder, "card.mock.json", r#"{"state":{"missingSlot":1}}"#);
    let checked = loomc(&folder, &["check", "card.loom", "--json"]);
    assert_eq!(checked.code, Some(1));
    let found = issues(&json::parse(&checked.stdout).unwrap());
    for (part, line) in [
        ("scenario must be the first step", Some(3)),
        ("unknown test command inventedStep", Some(4)),
        ("unknown scenario state slot missingSlot", None),
    ] {
        let named = found.iter().find(|issue| issue.1.contains(part));
        let named = named.unwrap_or_else(|| panic!("{part}: {found:?}"));
        assert!(line.is_none() || named.2 == line, "{named:?}");
    }
    write(&folder, "valid.loom", screen);
    write(
        &folder,
        "valid.mock.loom",
        r#"scenario "dark" {
    theme("dark")
    state(title: "Night")
}"#,
    );
    let valid = loomc(&folder, &["check", "valid.loom"]);
    assert_eq!(valid.code, Some(0), "{}", valid.stdout);
}

fn library(name: &str, functions: &[(&str, &str, &str)]) -> String {
    let functions: Vec<_> = functions
        .iter()
        .map(|(function, kind, access)| {
            format!(
                r#"{{"name":"{name}.{function}","parameters":[],"optional":0,"kind":"{kind}","access":"{access}","summary":"{function}"}}"#
            )
        })
        .collect();
    format!(
        r#"{{"name":"{name}","summary":"{name}","functions":[{}]}}"#,
        functions.join(",")
    )
}

#[test]
fn trust_profiles_preludes_and_libraries_apply_to_a_check() {
    let folder = Folder::new();
    write(
        &folder,
        "host.json",
        &library(
            "host",
            &[("ping", "action", "public"), ("secret", "action", "app")],
        ),
    );
    write(
        &folder,
        "extra.json",
        &library("extra", &[("label", "pure", "public")]),
    );
    let open = "import host\nimport extra\nVStack { Text(extra.label()); Button(\"Ping\") { host.ping() } }\n";
    write(&folder, "open.loom", open);
    write(
        &folder,
        "closed.loom",
        "import host\nButton(\"Secret\") { host.secret() }\n",
    );
    let check = |args: &[&str]| loomc(&folder, &[&["check"], args].concat());
    for trust in ["untrusted", "user", "app"] {
        let args = [
            "open.loom",
            "--library",
            "host.json",
            "--library",
            "extra.json",
            "--trust",
            trust,
            "--json",
        ];
        let checked = check(&args);
        assert_eq!(checked.code, Some(0), "{trust}: {}", checked.stdout);
    }
    for (trust, code) in [("app", 0), ("user", 1), ("untrusted", 1)] {
        let checked = check(&["closed.loom", "--library", "host.json", "--trust", trust]);
        assert_eq!(checked.code, Some(code), "{trust}: {}", checked.stdout);
    }
    let wrong = check(&["closed.loom", "--trust", "root"]);
    assert_eq!(wrong.code, Some(1));
    assert!(
        wrong
            .stderr
            .contains("--trust takes untrusted, user or app"),
        "{}",
        wrong.stderr
    );

    write(
        &folder,
        "skin.loom",
        "component Badge(label) { Text(label) }\n",
    );
    let export = [
        "export-profile",
        "profile",
        "--prelude",
        "skin.loom",
        "--library",
        "host.json",
    ];
    assert_eq!(loomc(&folder, &export).code, Some(0));
    let badge = "import host\nVStack { Badge(label: \"New\"); Button(\"Ping\") { host.ping() } }\n";
    write(&folder, "badge.loom", badge);
    assert_eq!(check(&["badge.loom"]).code, Some(1));
    let hosted = check(&["badge.loom", "--profile", "profile", "--trust", "user"]);
    assert_eq!(hosted.code, Some(0), "{}", hosted.stdout);

    let isolated = Folder::new();
    for (screen, function) in [("first", "one"), ("second", "two")] {
        write(
            &isolated,
            &format!("{screen}.libraries.json"),
            &library("fixture", &[(function, "pure", "public")]),
        );
        write(
            &isolated,
            &format!("{screen}.loom"),
            &format!("import fixture\nText(fixture.{function}())\n"),
        );
    }
    let batch = loomc(&isolated, &["check", ".", "--json"]);
    assert_eq!(batch.code, Some(0), "{}", batch.stdout);
    assert_eq!(
        json::parse(&batch.stdout).unwrap().integer("checked"),
        Some(2)
    );
}

#[test]
fn a_module_has_no_views_and_a_screen_names_its_unknown_strings() {
    let repo = Folder::new();
    let folder = "packages/Demo/Sources/Demo/Loom";
    let module = format!("{folder}/helpers.loom");
    write(&repo, &module, "component Chip(label) { Text(label) }\n");
    let checked = loomc(&repo, &["check", &module, "--json"]);
    assert_eq!(checked.code, Some(0), "{}", checked.stdout);
    let report = json::parse(&checked.stdout).unwrap();
    assert_eq!(
        (report.integer("checked"), report.integer("nodes")),
        (Some(1), Some(0))
    );

    write(
        &repo,
        "Telegram-Mac/en.lproj/Localizable.strings",
        r#""Demo.Title" = "Catalog Heading";"#,
    );
    write(
        &repo,
        "profile.json",
        r#"{"name":"Telegram","libraries":[]}"#,
    );
    let catalog = "VStack { Text(l10n(\"Demo.Title\")); Text(l10n(\"Demo.Missing\")) }\n";
    write(&repo, &format!("{folder}/catalog.loom"), catalog);
    let checked = loomc(
        &repo,
        &[
            "check",
            "catalog",
            "--repo",
            ".",
            "--profile",
            ".",
            "--json",
        ],
    );
    assert_eq!(checked.code, Some(1), "{}", checked.stdout);
    assert_eq!(
        issues(&json::parse(&checked.stdout).unwrap()),
        [(
            "error".into(),
            "unknown localization key Demo.Missing".into(),
            Some(1)
        )]
    );
}

#[test]
fn a_folder_is_read_without_its_hidden_and_foreign_folders() {
    let folder = Folder::new();
    let own = ["a/one.loom", "m/deep/two.loom", "z/three.loom"];
    let foreign = [
        ".build/copy.loom",
        "a/._one.loom",
        "m/node_modules/foreign.loom",
        "node_modules/foreign.loom",
        "submodules/foreign.loom",
    ];
    for name in own.iter().chain(&foreign) {
        write(&folder, name, "Text(\"screen\")\n");
    }
    #[cfg(windows)]
    {
        write(&folder, "a/hidden.loom", "Text(\"screen\")\n");
        let directory = loom_tools::windows_system_directory().unwrap();
        assert!(directory.is_absolute());
        let run = |program: &str, args: &[&str]| {
            let output = Command::new(directory.join(program))
                .current_dir(folder.join("a"))
                .args(args)
                .output()
                .unwrap();
            assert!(output.status.success(), "{output:?}");
        };
        run("attrib.exe", &["+h", "hidden.loom"]);
        run("cmd.exe", &["/d", "/c", "mklink", "/J", "up", ".."]);
    }
    let files = loom_tools::check::input_files(&folder).unwrap();
    let names = files.iter().map(|file| {
        let name = file.strip_prefix(&*folder).unwrap().to_str().unwrap();
        name.replace(std::path::MAIN_SEPARATOR, "/")
    });
    assert_eq!(names.collect::<Vec<_>>(), own);
    write(&folder, "a/broken.loom", "VStack { Text( }\n");
    let checked = loomc(&folder, &["check", folder.to_str().unwrap()]);
    assert_eq!(checked.code, Some(1), "{}", checked.stdout);
    assert!(
        checked.stdout.starts_with("Checked 3/4 files, 1 errors"),
        "{}",
        checked.stdout
    );
}

fn report_lines(report: &Value) -> Vec<String> {
    let issues = report.field("report").field("issues").as_list().unwrap();
    let place = |issue: &Value, key| issue.integer(key).unwrap_or(0);
    issues
        .iter()
        .map(|issue| {
            let file = Path::new(issue.string("file").unwrap())
                .file_name()
                .unwrap();
            let (line, column) = (place(issue, "line"), place(issue, "column"));
            let (severity, message) = (
                issue.string("severity").unwrap(),
                issue.string("message").unwrap(),
            );
            format!(
                "{}:{line}:{column} {severity} {message}",
                file.to_str().unwrap()
            )
        })
        .collect()
}

fn details(report: &Value, key: &str) -> BTreeMap<String, String> {
    let Some(table) = report.field("details").field(key).as_record() else {
        return BTreeMap::new();
    };
    let name = |file: &str| {
        Path::new(file)
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .to_owned()
    };
    table
        .iter()
        .map(|(file, value)| (name(file), protocol::encode(value)))
        .collect()
}

#[test]
fn a_folder_reports_what_every_screen_reports_alone() {
    let folder = Folder::new();
    write(
        &folder,
        "parts.loom",
        "component Chip(label) { Text(label) }\n",
    );
    let mut screens = vec!["parts.loom".to_owned()];
    for number in 100..160 {
        let name = format!("screen{number}");
        let save = |end: &str, text: &str| write(&folder, &format!("{name}{end}"), text);
        match number % 5 {
            0 => {
                save(".loom", "VStack { Text( }\n");
                save(".mock.json", r#"{"state":{"x":1}}"#);
            }
            1 => {
                let view = format!("Text(title).frame(width: 20).padding({number})");
                save(
                    ".loom",
                    &format!("state title = \"Hi\"\nVStack {{ {view} }}\n"),
                );
                save(
                    ".mock.json",
                    &format!(r#"{{"state":{{"missing{number}":1}}}}"#),
                );
            }
            2 => {
                let chip = format!("VStack {{ Chip(label: \"{number}\") }}\n");
                save(".loom", &format!("import Chip from \"parts\"\n{chip}"));
                save(
                    ".test.loom",
                    &format!("test \"t\" {{\n    invented{number}(\"t\")\n}}\n"),
                );
            }
            3 => {
                let rows = format!("ForEach(0..<3) {{ i in Text(\"{number}\") }}");
                save(
                    ".loom",
                    &format!("VStack {{ {rows}; missing{number}() }}\n"),
                );
            }
            _ => {
                let state = format!("state title = \"{number}\"\n");
                save(
                    ".loom",
                    &format!("{state}VStack {{ Text(title); Text(\"b\") }}\n"),
                );
                save(".mock.json", r#"{"state":{"title":"x"}}"#);
                if number % 2 == 0 {
                    save(".budget.json", r#"{"cost":{"views":1}}"#);
                }
            }
        }
        screens.push(format!("{name}.loom"));
    }
    let environment = Environment::default();
    let report = |path: &Path| {
        let report = environment.check(path).unwrap();
        json::parse(&report.host_report(false, false)).unwrap()
    };
    let alone: Vec<_> = screens
        .iter()
        .map(|name| report(&folder.join(name)))
        .collect();
    let together = report(&folder);
    assert_eq!(
        report_lines(&together),
        alone.iter().flat_map(report_lines).collect::<Vec<_>>()
    );
    for key in ["files", "checked", "nodes"] {
        let count = |report: &Value| report.field("report").integer(key).unwrap();
        assert_eq!(
            count(&together),
            alone.iter().map(count).sum::<i64>(),
            "{key}"
        );
    }
    let severity = |kind: &str| {
        let found = issues(together.field("report"));
        found.iter().filter(|issue| issue.0 == kind).count()
    };
    assert_eq!(severity("skipped"), 12);
    assert!(severity("warning") > 0);
    for key in ["cost", "costLimit", "costLimitSource", "costRegressions"] {
        let joined: BTreeMap<_, _> = alone
            .iter()
            .flat_map(|report| details(report, key))
            .collect();
        assert_eq!(details(&together, key), joined, "{key}");
    }
    assert_eq!(details(&together, "costRegressions").len(), 6);
    assert_eq!(
        report(&folder).string("message"),
        together.string("message")
    );
}

#[test]
fn wrong_arguments_and_unknown_options_are_named() {
    let folder = Folder::new();
    let unknown = loomc(&folder, &["check", "--bogus"]);
    assert_eq!(unknown.code, Some(1));
    assert!(
        unknown.stderr.contains("unknown option --bogus"),
        "{}",
        unknown.stderr
    );
    let many = loomc(&folder, &["check", "a.loom", "b.loom", "--json"]);
    assert_eq!(many.code, Some(1));
    let report = json::parse(&many.stdout).unwrap();
    assert_eq!(report.field("ok"), &Value::Bool(false));
    assert!(
        report
            .string("error")
            .unwrap()
            .contains("wrong number of arguments")
    );
    let missing = loomc(&folder, &["check", "nope.loom"]);
    assert_eq!(missing.code, Some(1));
    assert!(
        missing.stderr.contains("screen or path not found"),
        "{}",
        missing.stderr
    );
}

#[test]
fn a_picture_without_a_size_is_a_warning() {
    let folder = Folder::new();
    write(&folder, "bad.loom", "VStack {\n    Image(\"photo:1\")\n}\n");
    write(
        &folder,
        "good.loom",
        "VStack {\n    Image(\"photo:1\").frame(width: 120, height: 90)\n}\n",
    );
    let check = |name: &str| {
        let checked = loomc(&folder, &["check", name, "--json"]);
        assert_eq!(checked.code, Some(0), "{}", checked.stdout);
        issues(&json::parse(&checked.stdout).unwrap())
    };
    let bad = check("bad.loom");
    assert_eq!(bad.len(), 1);
    assert_eq!((bad[0].0.as_str(), bad[0].2), ("warning", Some(2)));
    assert!(
        bad[0]
            .1
            .starts_with("a picture without a size or a placeholder"),
        "{}",
        bad[0].1
    );
    assert!(check("good.loom").is_empty());
}
